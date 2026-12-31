//! Scans that start at set times (IDX-13).
//!
//! `nearfold_schedule` decides when. A thread asks it and puts ordinary scans in the queue, so nothing here
//! reads a folder. Without a schedule it sleeps.

use crate::error::Result;
use crate::jobs::{Origin, Shared, running};
use crate::log::Event;
use crate::scanner::{Wish, lock};
use crate::settings;
use crate::types::{AutomaticStatus, HeldScan, JobKind};
use nearfold_schedule::{self as schedule, Config, Decision, Held, Record, Scheduler, Time};
use rusqlite::{Connection, OptionalExtension};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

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
    /// Set when there may be something to do now, until the thread has seen it.
    rung: Mutex<bool>,
    bell: Condvar,
    status: Mutex<AutomaticStatus>,
    clock: Option<Clock>,
    idle: Option<IdleTime>,
}

impl Automatic {
    pub fn new(clock: Option<Clock>, idle: Option<IdleTime>) -> Self {
        Self {
            rung: Mutex::new(false),
            bell: Condvar::new(),
            status: Mutex::default(),
            clock,
            idle,
        }
    }

    /// Settings, the pause or a job changed, or the app closes.
    pub fn ring(&self) {
        *lock(&self.rung) = true;
        self.bell.notify_all();
    }

    fn wait(&self, longest: Duration) {
        let (mut rung, _) = self
            .bell
            .wait_timeout_while(lock(&self.rung), longest, |rung| !*rung)
            .unwrap_or_else(PoisonError::into_inner);
        *rung = false;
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

#[derive(Default)]
struct Work {
    scheduler: Scheduler,
    /// The scans of the schedule that have not all ended, and whether they were stopped from here.
    run: Option<(Vec<i64>, bool)>,
}

pub fn run(shared: &Shared, connection: &Connection) {
    let mut work = Work::default();
    while !shared.closing.load(Ordering::Acquire) {
        // A damaged index has to be rebuilt first.
        let wait = if shared.damaged.load(Ordering::Acquire) {
            LONG
        } else {
            work.step(shared, connection).unwrap_or_else(|error| {
                shared.log.write(Event::Failed { code: error.code });
                Duration::from_secs(60)
            })
        };
        shared.automatic.wait(wait);
    }
}

impl Work {
    /// Does what is to be done now, and says how long to wait after that.
    fn step(&mut self, shared: &Shared, connection: &Connection) -> Result<Duration> {
        let config = settings::schedule(connection)?;
        let time = shared.automatic.time(connection)?;
        let (wait, decision) = self.schedule(shared, connection, config, time)?;
        *lock(&shared.automatic.status) = self.status(connection, decision)?;
        Ok(wait)
    }

    fn schedule(
        &mut self,
        shared: &Shared,
        connection: &Connection,
        config: Config,
        time: Time,
    ) -> Result<(Duration, Decision)> {
        let around = schedule::Surroundings {
            on_battery: shared.pace.around().is_some_and(|around| around.on_battery),
            idle_seconds: shared.automatic.idle.as_ref().and_then(|idle| idle()),
        };
        let is_off = config.frequency == schedule::Frequency::Off;
        if let Some((jobs, stopped)) = &self.run {
            let ends: Vec<Option<ScanEnd>> = jobs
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
            } else if any(ScanEnd::Cancelled) {
                schedule::Ended::Cancelled
            } else if any(ScanEnd::Complete) {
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
        // Scans that the person started count too, once every folder had one.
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

    fn status(&self, connection: &Connection, decision: Decision) -> Result<AutomaticStatus> {
        let pause = read_record(connection)?.1.pause;
        Ok(AutomaticStatus {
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

/// How a scan ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScanEnd {
    Complete,
    Cancelled,
    Failed,
}

/// `None` while it waits or runs.
fn end_of(connection: &Connection, job: i64) -> Result<Option<ScanEnd>> {
    let found: Option<String> = connection
        .prepare_cached("SELECT state FROM scan_jobs WHERE id = ?1")?
        .query_row([job], |row| row.get(0))
        .optional()?;
    Ok(match found {
        None => Some(ScanEnd::Cancelled),
        Some(state) => match state.as_str() {
            "queued" | "running" | "paused" => None,
            "completed" => Some(ScanEnd::Complete),
            "failed" => Some(ScanEnd::Failed),
            _ => Some(ScanEnd::Cancelled),
        },
    })
}
