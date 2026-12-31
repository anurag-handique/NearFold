//! Scans that start by themselves: when a watched folder changes (ADV-01), and at set times (IDX-13).
//!
//! `nearfold_watch` and `nearfold_schedule` decide when. A thread asks them and puts ordinary scans in the
//! queue, so nothing here reads a folder. It sleeps until something happens.

use crate::error::Result;
use crate::jobs::{Origin, Shared, running};
use crate::log::Event;
use crate::platform;
use crate::policy::{self, ExclusionKind, SystemFolders};
use crate::scanner::{Wish, lock};
use crate::settings;
use crate::types::{AutomaticStatus, HeldScan, JobKind, WatchState, WatchedFolder};
use nearfold_schedule::{self as schedule, Config, Decision, Held, Record, Scheduler, Time};
use nearfold_watch::{
    Bell, CheckEnd, Ended as NotWatched, Ignore, Status, System, Timing, Watcher,
};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Local time and UTC, for tests of the schedule.
pub type Clock = Arc<dyn Fn() -> Time + Send + Sync>;
/// Seconds since the person last used the PC, or `None` when the system cannot say.
pub type IdleTime = Arc<dyn Fn() -> Option<i64> + Send + Sync>;

/// Not a setting: what the schedule has to remember, and the person's pause.
pub const RECORD: &str = "schedule.record";
/// How often it looks whether the person came back, while a scheduled scan runs.
const WHILE_RUNNING: Duration = Duration::from_secs(5);
/// Nothing is planned.
const LONG: Duration = Duration::from_secs(60 * 60);

/// What other threads need of it.
pub struct Automatic {
    bell: Bell,
    /// Folders, skip rules, settings or the pause changed.
    reload: AtomicBool,
    status: Mutex<AutomaticStatus>,
    clock: Option<Clock>,
    idle: Option<IdleTime>,
}

impl Automatic {
    pub fn new(
        clock: Option<Clock>,
        idle: Option<IdleTime>,
        timing: Option<Timing>,
    ) -> (Self, Watcher) {
        let watcher = Watcher::new(Box::new(System), timing.unwrap_or_default());
        let automatic = Self {
            bell: watcher.bell(),
            reload: AtomicBool::new(true),
            status: Mutex::default(),
            clock,
            idle,
        };
        (automatic, watcher)
    }

    /// Something may have to be done now.
    pub fn ring(&self) {
        self.bell.ring();
    }

    pub fn reload(&self) {
        self.reload.store(true, Ordering::Release);
        self.ring();
    }

    pub fn status(&self) -> AutomaticStatus {
        lock(&self.status).clone()
    }

    pub fn time(&self, connection: &Connection) -> Result<Time> {
        match &self.clock {
            Some(clock) => Ok(clock()),
            None => local_time(connection),
        }
    }
}

/// SQLite knows the local time zone, so nothing else is needed for it.
pub fn local_time(connection: &Connection) -> Result<Time> {
    Ok(connection
        .prepare_cached(
            "SELECT unixepoch('now'), unixepoch('now', 'localtime') - unixepoch('now')",
        )?
        .query_row([], |row| {
            Ok(Time {
                utc: row.get(0)?,
                offset: row.get(1)?,
            })
        })?)
}

fn read_record(connection: &Connection) -> Result<(Option<String>, Record)> {
    let text = settings::read(connection, RECORD)?;
    let record = text
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default();
    Ok((text, record))
}

/// Both the person and the thread below change it, so a change starts again when it was not based on the
/// latest one.
pub fn change_record(
    connection: &Connection,
    mut change: impl FnMut(&mut Record),
) -> Result<Record> {
    loop {
        let (old, before) = read_record(connection)?;
        let mut record = before;
        change(&mut record);
        if record == before {
            return Ok(record);
        }
        let text = serde_json::to_string(&record).unwrap_or_default();
        let stored = match old {
            Some(old) => connection.execute(
                "UPDATE app_settings SET value = ?2 WHERE key = ?1 AND value = ?3",
                (RECORD, text, old),
            )?,
            None => connection.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                (RECORD, text),
            )?,
        };
        if stored > 0 {
            return Ok(record);
        }
    }
}

struct Watched {
    path: PathBuf,
    ignore: Ignore,
}

#[derive(Default)]
struct Work {
    scheduler: Scheduler,
    config: Config,
    watched: BTreeMap<i64, Watched>,
    /// Scans asked for by watching, by folder.
    checks: BTreeMap<i64, i64>,
    /// Folders that changed while they were being scanned.
    again: BTreeSet<i64>,
    /// The scans of the schedule that have not all ended, and whether they were stopped from here.
    run: Option<(Vec<i64>, bool)>,
}

pub fn run(shared: &Shared, mut watcher: Watcher, connection: &Connection) {
    let bell = watcher.bell();
    let mut work = Work::default();
    while !shared.closing.load(Ordering::Acquire) {
        // A damaged index has to be rebuilt first.
        let wait = if shared.damaged.load(Ordering::Acquire) {
            LONG
        } else {
            work.step(shared, &mut watcher, connection)
                .unwrap_or_else(|error| {
                    shared.log.write(Event::Failed { code: error.code });
                    shared.automatic.reload.store(true, Ordering::Release);
                    Duration::from_secs(60)
                })
        };
        bell.wait(wait);
    }
}

impl Work {
    /// Does what is to be done now, and says how long to wait after that.
    fn step(
        &mut self,
        shared: &Shared,
        watcher: &mut Watcher,
        connection: &Connection,
    ) -> Result<Duration> {
        if shared.automatic.reload.swap(false, Ordering::AcqRel) {
            self.load(shared, watcher, connection)?;
        }
        let time = shared.automatic.time(connection)?;
        let paused = schedule::is_paused(&read_record(connection)?.1, time);
        if paused {
            watcher.pause();
            self.stop(shared, connection)?;
        } else {
            watcher.resume(Instant::now());
        }
        self.watch(shared, watcher, connection)?;
        let (wait, decision) = self.schedule(shared, connection, time)?;
        let status = self.status(watcher, connection, decision)?;
        *lock(&shared.automatic.status) = status;
        let wait = wait.min(watcher.next(Instant::now()));
        // Its end is a time, and nothing rings then.
        Ok(if paused {
            wait.min(Duration::from_secs(schedule::LOOK_EVERY as u64))
        } else {
            wait
        })
    }

    fn load(
        &mut self,
        shared: &Shared,
        watcher: &mut Watcher,
        connection: &Connection,
    ) -> Result<()> {
        self.config = settings::schedule(connection)?;
        let roots: Vec<(i64, String)> = connection
            .prepare_cached("SELECT id, path FROM scan_roots WHERE watched = 1")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let gone: Vec<i64> = self
            .watched
            .keys()
            .filter(|id| !roots.iter().any(|(root, _)| root == *id))
            .copied()
            .collect();
        for id in gone {
            watcher.stop_watching(id);
            self.watched.remove(&id);
            self.checks.remove(&id);
            self.again.remove(&id);
        }
        for (id, path) in roots {
            let path = PathBuf::from(path);
            let ignore = ignored(connection, id, &shared.system, &shared.data)?;
            // Watching starts again only when it has to: until it is ready, nothing is noticed.
            if self
                .watched
                .get(&id)
                .is_none_or(|known| known.path != path || known.ignore != ignore)
            {
                watcher.watch(id, &path, ignore.clone(), Instant::now());
                self.watched.insert(id, Watched { path, ignore });
            }
        }
        Ok(())
    }

    fn watch(
        &mut self,
        shared: &Shared,
        watcher: &mut Watcher,
        connection: &Connection,
    ) -> Result<()> {
        let mut ended = Vec::new();
        for (root, job) in &self.checks {
            if let Some(end) = end_of(connection, *job)? {
                ended.push((*root, end));
            }
        }
        for (root, end) in ended {
            self.checks.remove(&root);
            watcher.finished(root, end, Instant::now());
        }
        self.again.extend(watcher.due(Instant::now()));
        for root in self.again.clone() {
            match start(shared, connection, root, Origin::Watch) {
                Ok(Some(job)) => {
                    self.again.remove(&root);
                    self.checks.insert(root, job);
                }
                // A scan that already runs may have passed the place that changed. Its end rings.
                Ok(None) => {}
                Err(error) => {
                    self.again.remove(&root);
                    watcher.finished(root, CheckEnd::Failed, Instant::now());
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn schedule(
        &mut self,
        shared: &Shared,
        connection: &Connection,
        time: Time,
    ) -> Result<(Duration, Decision)> {
        let around = schedule::Surroundings {
            on_battery: shared.pace.around().is_some_and(|around| around.on_battery),
            idle_seconds: shared.automatic.idle.as_ref().and_then(|idle| idle()),
        };
        let config = self.config;
        let is_off = config.frequency == schedule::Frequency::Off;
        if let Some((jobs, stopped)) = &self.run {
            let ends: Vec<Option<CheckEnd>> = jobs
                .iter()
                .map(|job| end_of(connection, *job))
                .collect::<Result<_>>()?;
            if ends.iter().any(Option::is_none) {
                let (_, record) = read_record(connection)?;
                if is_off || schedule::should_stop(&config, &record, time, around) {
                    self.stop(shared, connection)?;
                }
                return Ok((WHILE_RUNNING, Decision::Next(time.utc)));
            }
            let any = |end| ends.contains(&Some(end));
            let how = if *stopped {
                schedule::Ended::Stopped
            } else if any(CheckEnd::Cancelled) {
                schedule::Ended::Cancelled
            } else if any(CheckEnd::Complete) {
                schedule::Ended::Completed
            } else {
                schedule::Ended::Failed
            };
            self.run = None;
            change_record(connection, |record| {
                schedule::ended(&config, record, time, how);
            })?;
        }
        // Without a schedule nothing has to wake up for it.
        if is_off {
            return Ok((LONG, Decision::Off));
        }
        let roots: Vec<i64> = connection
            .prepare_cached("SELECT id FROM scan_roots ORDER BY id")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if roots.is_empty() {
            return Ok((LONG, Decision::Off));
        }
        // Scans that the person or watching started count too, once every folder had one.
        let all_scanned: Option<i64> = connection
            .prepare_cached(
                "SELECT iif(count(*) = count(last_scan_ns), min(last_scan_ns) / 1000000000, NULL)
                 FROM scan_roots WHERE status <> 'unavailable'",
            )?
            .query_row([], |row| row.get(0))?;
        change_record(connection, |record| {
            if let Some(utc) = all_scanned.filter(|at| Some(*at) > record.done_at) {
                let then = Time { utc, ..time };
                schedule::ended(&config, record, then, schedule::Ended::Completed);
            }
        })?;
        let (_, mut record) = read_record(connection)?;
        let answer = self.scheduler.decide(&config, &mut record, time, around);
        if answer.changed {
            // It puts right what a changed clock did, and does the same again if this comes to nothing.
            let mut again = Scheduler::default();
            change_record(connection, |record| {
                again.decide(&config, record, time, around);
            })?;
        }
        if let Decision::Due(_) = answer.decision {
            let mut jobs = Vec::new();
            for root in roots {
                // A scan of this folder that runs already will do.
                match start(shared, connection, root, Origin::Schedule)? {
                    Some(job) => jobs.push(job),
                    None => jobs.extend(running(&lock(&shared.active)).map(|active| active.job)),
                }
            }
            self.run = Some((jobs, false));
            return Ok((WHILE_RUNNING, answer.decision));
        }
        let wait = Duration::from_secs(answer.look_again.max(1) as u64);
        Ok((wait, answer.decision))
    }

    /// Stops the scans that were started from here. Those that the person asked for go on.
    fn stop(&mut self, shared: &Shared, connection: &Connection) -> Result<()> {
        if let Some((_, stopped)) = &mut self.run {
            *stopped = true;
        }
        let jobs: Vec<i64> = connection
            .prepare_cached(
                "SELECT id FROM scan_jobs
                 WHERE origin <> 'person' AND state IN ('queued', 'running', 'paused')",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for job in jobs {
            shared.cancel(connection, job)?;
        }
        Ok(())
    }

    fn status(
        &self,
        watcher: &mut Watcher,
        connection: &Connection,
        decision: Decision,
    ) -> Result<AutomaticStatus> {
        let mut folders = Vec::new();
        for id in self.watched.keys() {
            let state = match watcher.status(*id, Instant::now()) {
                Some(Status::Watching) => WatchState::Watching,
                Some(Status::Starting) => WatchState::Starting,
                Some(Status::FromTimeToTime(why)) => match why {
                    NotWatched::Gone => WatchState::Gone,
                    NotWatched::NotSupported => WatchState::NotSupported,
                    NotWatched::TooMany => WatchState::TooMany,
                    NotWatched::Failed => WatchState::Failed,
                },
                Some(Status::Paused) | None => WatchState::Paused,
            };
            folders.push(WatchedFolder {
                root_id: *id,
                state,
            });
        }
        let pause = read_record(connection)?.1.pause;
        Ok(AutomaticStatus {
            folders,
            paused: pause != schedule::Pause::Not,
            paused_until_ms: match pause {
                schedule::Pause::For { from, seconds } => Some((from + seconds) * 1000),
                _ => None,
            },
            scheduled: decision != Decision::Off,
            running: self.run.is_some(),
            next_ms: match decision {
                Decision::Next(at) if self.run.is_none() => Some(at * 1000),
                _ => None,
            },
            held: match decision {
                Decision::Held(why) => Some(match why {
                    Held::Paused => HeldScan::Paused,
                    Held::Settling => HeldScan::Settling,
                    Held::Battery => HeldScan::Battery,
                    Held::PersonActive => HeldScan::PersonActive,
                    Held::IdleUnknown => HeldScan::IdleUnknown,
                    Held::RetryLater => HeldScan::RetryLater,
                }),
                _ => None,
            },
        })
    }
}

/// Puts a scan in the queue. `None` when that folder is being scanned already.
fn start(
    shared: &Shared,
    connection: &Connection,
    root: i64,
    origin: Origin,
) -> Result<Option<i64>> {
    let mut active = lock(&shared.active);
    if running(&active).is_some_and(|active| {
        (active.kind, active.root) == (JobKind::Scan, Some(root))
            && active.control.wish() != Wish::Cancel
    }) {
        return Ok(None);
    }
    let _room = shared.make_room();
    shared
        .add(&mut active, connection, JobKind::Scan, Some(root), origin)
        .map(Some)
}

/// `None` while it waits or runs.
fn end_of(connection: &Connection, job: i64) -> Result<Option<CheckEnd>> {
    let found: Option<(String, String)> = connection
        .prepare_cached(
            "SELECT j.state, r.status FROM scan_jobs j JOIN scan_roots r ON r.id = j.root_id
             WHERE j.id = ?1",
        )?
        .query_row([job], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    Ok(match found {
        None => Some(CheckEnd::Cancelled),
        Some((state, root)) => match state.as_str() {
            "queued" | "running" | "paused" => None,
            "completed" => Some(CheckEnd::Complete),
            "failed" if root == "unavailable" => Some(CheckEnd::Unavailable),
            "failed" => Some(CheckEnd::Failed),
            _ => Some(CheckEnd::Cancelled),
        },
    })
}

/// What a scan of this folder skips. Nearfold's own folder is always in it: it changes with every scan.
fn ignored(
    connection: &Connection,
    root: i64,
    system: &SystemFolders,
    data: &Path,
) -> Result<Ignore> {
    let mut ignore = Ignore {
        folders: vec![data.to_owned()],
        ..Ignore::default()
    };
    if settings::is_on(connection, settings::SKIP_SYSTEM)? {
        ignore.folders.extend(system.0.iter().cloned());
        let names = platform::SYSTEM_FOLDER_NAMES.iter();
        ignore
            .folder_names
            .extend(names.map(|name| (*name).to_owned()));
    }
    for rule in policy::list_exclusions(connection)? {
        if rule.root_id.is_some_and(|id| id != root) {
            continue;
        }
        match rule.kind {
            ExclusionKind::Path => ignore.folders.push(rule.pattern.into()),
            ExclusionKind::DirName => ignore.folder_names.push(rule.pattern),
            ExclusionKind::Extension => ignore.extensions.push(rule.pattern),
        }
    }
    Ok(ignore)
}
