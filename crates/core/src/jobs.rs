//! The queue of background work. One job runs at a time, whatever its kind, so that two of them never
//! compete for a drive. The others wait as rows in the index, which is why the queue survives a restart.
//!
//! A new kind of job needs a `JobKind`, a `Task` and a way to prepare it in `claim`; waiting, pausing,
//! cancelling and pace then work as for the others.

use crate::automatic::{self, Automatic};
use crate::copies;
use crate::db;
use crate::engine::Parts;
use crate::error::{Error, ErrorCode, Result};
use crate::insights;
use crate::log::{Event, Log};
use crate::meaning::{self, MeaningModel};
use crate::notices::{self, Ended, Notify};
use crate::organise::{self, Organise};
use crate::platform;
use crate::policy::{Policy, SystemFolders};
use crate::recent;
use crate::scanner::{self, Control, Pace, Scan, Wish, lock};
use crate::settings;
use crate::texts::{self, DocumentReader};
use crate::types::JobKind;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Reasons kept for skipped items; the count stays exact beyond that.
const MAX_REASONS: i64 = 10_000;
/// Skipped items written to the log for each job.
const MAX_LOGGED: i64 = 100;
/// Old jobs kept for the history, for each kind that is about every folder.
const KEPT_JOBS: i64 = 20;

/// The job that has its turn.
pub struct Active {
    pub job: i64,
    pub kind: JobKind,
    /// `None` when the job is about every folder.
    pub root: Option<i64>,
    pub control: Arc<Control>,
    /// Taken by the worker when it begins.
    task: Option<Task>,
}

enum Task {
    Scan(Box<Scan>),
    Copies(Box<Background>),
    Texts(Box<Background>, Arc<dyn DocumentReader>),
    Meaning(Box<Background>, Arc<dyn MeaningModel>),
    Moves(Box<Organise>),
}

/// A job about every folder, and what it needs. A scan has more of its own.
pub struct Background {
    pub index: PathBuf,
    pub job: i64,
    pub kind: JobKind,
    pub control: Arc<Control>,
    pub waiting: Arc<AtomicUsize>,
    pub damaged: Arc<AtomicBool>,
    pub log: Arc<Log>,
}

impl Background {
    /// Runs `work` to its end and records the result. It answers whether everything was done, or it was
    /// asked to stop. Errors end the job, never the app.
    pub fn run(&self, work: impl FnOnce() -> Result<bool>) {
        let (kind, job) = (self.kind, self.job);
        let started = Instant::now();
        self.log.write(Event::WorkStarted { kind, job });
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
                Err(Error::new(
                    ErrorCode::Internal,
                    "The job stopped because of a fault in Nearfold.",
                ))
            });
        let state = match (&result, self.control.wish()) {
            (Ok(true), _) => "completed",
            (Ok(false), Wish::Interrupt) => "interrupted",
            (Ok(false), _) => "cancelled",
            (Err(_), _) => "failed",
        };
        for error in [result.err(), self.record_end(state).err()]
            .into_iter()
            .flatten()
        {
            if error.code == ErrorCode::IndexDamaged {
                self.damaged.store(true, Ordering::Release);
            }
            self.log.write(Event::Failed { code: error.code });
        }
        self.log.write(Event::WorkEnded {
            kind,
            job,
            state,
            files: self.control.files.load(Ordering::Relaxed),
            skipped: self.control.skipped.load(Ordering::Relaxed),
            ms: started.elapsed().as_millis(),
        });
        self.control.finished.store(true, Ordering::Release);
    }

    fn record_end(&self, state: &str) -> Result<()> {
        let connection = db::connect(&self.index)?;
        let control = &self.control;
        connection.execute(
            "UPDATE scan_jobs SET state = ?2, files_seen = ?3, bytes_seen = ?4, errors = ?5,
                 finished_ns = ?6 WHERE id = ?1",
            (
                self.job,
                state,
                control.files.load(Ordering::Relaxed),
                control.bytes.load(Ordering::Relaxed),
                control.skipped.load(Ordering::Relaxed),
                platform::now_ns(),
            ),
        )?;
        connection.execute(
            "DELETE FROM scan_jobs WHERE kind = ?1 AND id NOT IN (
                 SELECT id FROM scan_jobs WHERE kind = ?1 ORDER BY id DESC LIMIT ?2)",
            (self.kind.as_str(), KEPT_JOBS),
        )?;
        Ok(())
    }

    /// Records why a file was left out.
    pub fn note(&self, connection: &Connection, path: &str, reason: &'static str) -> Result<()> {
        let count = self.control.skipped.fetch_add(1, Ordering::Relaxed);
        if count < MAX_REASONS {
            connection
                .prepare_cached(
                    "INSERT INTO scan_errors (job_id, path, reason) VALUES (?1, ?2, ?3)",
                )?
                .execute((self.job, path, reason))?;
        }
        if count < MAX_LOGGED {
            let job = self.job;
            self.log.write(Event::Skipped { job, reason, path });
        }
        Ok(())
    }

    /// Lets others write first. Call it between two changes to the index.
    pub fn give_way(&self) {
        let since = Instant::now();
        while self.waiting.load(Ordering::Acquire) > 0 && since.elapsed() < Duration::from_secs(1) {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// What the jobs and the index both need.
pub struct Shared {
    pub path: PathBuf,
    pub data: PathBuf,
    pub system: SystemFolders,
    pub active: Mutex<Option<Active>>,
    changed: Condvar,
    pub closing: AtomicBool,
    /// Other threads waiting to write; a job gives way to them.
    pub waiting: Arc<AtomicUsize>,
    /// Damage found while the index was in use.
    pub damaged: Arc<AtomicBool>,
    pub pace: Arc<Pace>,
    pub notify: Option<Notify>,
    pub reader: Option<Arc<dyn DocumentReader>>,
    pub meaning: Option<Arc<dyn MeaningModel>>,
    pub only: Option<PathBuf>,
    /// Held while the file with the storage history is open.
    history: Mutex<()>,
    pub log: Arc<Log>,
    /// Scans that start by themselves.
    pub automatic: Automatic,
}

pub struct Room<'a>(&'a AtomicUsize);

impl Drop for Room<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// Who asked for a job. Only for scans is it ever something else than the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Person,
    Watch,
    Schedule,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Watch => "watch",
            Self::Schedule => "schedule",
        }
    }
}

pub fn running(active: &Option<Active>) -> Option<&Active> {
    active
        .as_ref()
        .filter(|active| !active.control.finished.load(Ordering::Acquire))
}

pub struct Queue {
    pub shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    /// Starts scans by itself, and has no work of its own that could be lost.
    automatic: Option<JoinHandle<()>>,
}

impl Queue {
    /// Goes on with whatever waited when the app was closed.
    pub fn open(
        connection: &Connection,
        path: PathBuf,
        data: PathBuf,
        system: SystemFolders,
        pace: Pace,
        parts: Parts,
        log: Arc<Log>,
    ) -> Result<Self> {
        // A job that still says it runs did not end in an orderly way. It is not started again by itself,
        // because it may be the reason why the app stopped.
        // Only the scan right after a move does, once, because until then the index has the old places.
        connection.execute(
            "INSERT INTO scan_jobs (root_id, kind, state, started_ns)
             SELECT s.root_id, 'scan', 'queued', ?1 FROM scan_jobs s
             WHERE s.kind = 'scan' AND s.state IN ('running', 'interrupted')
                 AND NOT EXISTS (SELECT 1 FROM scan_jobs later WHERE later.root_id = s.root_id
                     AND later.id > s.id AND later.kind IN ('scan', 'moves'))
                 AND 'moves' = (SELECT kind FROM scan_jobs before
                     WHERE before.root_id = s.root_id AND before.id < s.id
                         AND before.kind IN ('scan', 'moves')
                     ORDER BY before.id DESC LIMIT 1)",
            [platform::now_ns()],
        )?;
        connection.execute_batch(
            "UPDATE scan_jobs SET state = 'interrupted' WHERE state = 'running';
             -- Watching and the schedule decide anew what is needed.
             UPDATE scan_jobs SET state = 'interrupted'
                 WHERE origin <> 'person' AND state IN ('queued', 'paused');
             -- Files only move while the person is there, so what was left of a move does not go on by itself.
             UPDATE scan_jobs SET state = 'interrupted'
                 WHERE kind = 'moves' AND state IN ('queued', 'paused');
             UPDATE scan_roots SET status = 'ready' WHERE status IN ('scanning', 'paused');",
        )?;
        let (automatic, watcher) = Automatic::new(parts.clock, parts.idle, parts.watch_timing);
        let shared = Arc::new(Shared {
            path,
            data,
            system,
            active: Mutex::new(None),
            changed: Condvar::new(),
            closing: AtomicBool::new(false),
            waiting: Arc::default(),
            damaged: Arc::default(),
            pace: Arc::new(pace),
            notify: parts.notify,
            reader: parts.reader,
            meaning: parts.meaning,
            only: parts.only,
            history: Mutex::new(()),
            log,
            automatic,
        });
        let worker = Arc::clone(&shared);
        let connection = db::connect(&shared.path)?;
        let starter = Arc::clone(&shared);
        let own = db::connect(&shared.path)?;
        Ok(Self {
            automatic: Some(
                std::thread::Builder::new()
                    .name("automatic".into())
                    .spawn(move || automatic::run(&starter, watcher, &own))?,
            ),
            shared,
            worker: Some(
                std::thread::Builder::new()
                    .name("jobs".into())
                    .spawn(move || worker.work(&connection))?,
            ),
        })
    }

    /// Stops a job at the next safe point, or takes it out of the queue.
    pub fn cancel_waiting(connection: &Connection, job: i64) -> Result<()> {
        connection.execute(
            "UPDATE scan_jobs SET state = 'cancelled', finished_ns = ?2
             WHERE id = ?1 AND state = 'queued'",
            (job, platform::now_ns()),
        )?;
        Ok(())
    }
}

impl Drop for Queue {
    /// Closing the app stops the job at the next safe point. It goes on at the next start: a scan by
    /// looking again, finding copies from where it was. A paused job is still paused then.
    fn drop(&mut self) {
        let mut stopped = None;
        {
            let active = lock(&self.shared.active);
            self.shared.closing.store(true, Ordering::Release);
            if let Some(active) = running(&active) {
                stopped = Some((active.job, active.control.wish()));
                active.control.ask(Wish::Interrupt);
            }
        }
        self.shared.changed.notify_all();
        self.shared.automatic.ring();
        if let Some(automatic) = self.automatic.take() {
            let _ = automatic.join();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Some((job, wish)) = stopped {
            let state = match wish {
                Wish::Pause => "paused",
                _ => "queued",
            };
            // If this fails the job stays interrupted, and the person can start it again.
            let _ = db::connect(&self.shared.path).and_then(|connection| {
                Ok(connection.execute(
                    "UPDATE scan_jobs SET state = ?2, finished_ns = NULL
                     WHERE id = ?1 AND state IN ('interrupted', 'running')",
                    (job, state),
                )?)
            });
        }
    }
}

impl Shared {
    /// Asks a running job to give way for as long as the result is kept.
    pub fn make_room(&self) -> Room<'_> {
        self.waiting.fetch_add(1, Ordering::Release);
        Room(&self.waiting)
    }

    /// Stops a job, or takes it out of the queue. A job that has ended stays as it is.
    pub fn cancel(&self, connection: &Connection, job: i64) -> Result<()> {
        let active = lock(&self.active);
        if let Some(active) = active.as_ref().filter(|active| active.job == job) {
            active.control.ask(Wish::Cancel);
            return Ok(());
        }
        let _room = self.make_room();
        Queue::cancel_waiting(connection, job)
    }

    /// Adds a job, and starts it if nothing else runs. The same job is never there twice: asking again
    /// gives the one that waits or runs. Call it with `active` locked.
    pub fn add(
        &self,
        active: &mut Option<Active>,
        connection: &Connection,
        kind: JobKind,
        root: Option<i64>,
        origin: Origin,
    ) -> Result<i64> {
        // What the person asks for too is theirs from then on, so that nothing else stops it.
        let theirs = |job: i64| -> Result<i64> {
            if origin == Origin::Person {
                connection.execute(
                    "UPDATE scan_jobs SET origin = 'person' WHERE id = ?1 AND origin <> 'person'",
                    [job],
                )?;
            }
            Ok(job)
        };
        let live = running(active);
        if let Some(live) = live.filter(|live| {
            (live.kind, live.root) == (kind, root) && live.control.wish() != Wish::Cancel
        }) {
            return theirs(live.job);
        }
        let place = match root {
            Some(root) => connection
                .query_row("SELECT id FROM scan_roots WHERE id = ?1", [root], |row| {
                    row.get(0)
                })
                .optional()?
                .ok_or_else(|| {
                    Error::new(ErrorCode::NotFound, "That folder is not in Nearfold.")
                })?,
            None => connection
                .query_row("SELECT min(id) FROM scan_roots", [], |row| {
                    row.get::<_, Option<i64>>(0)
                })?
                .ok_or_else(|| Error::new(ErrorCode::NotFound, "Add a folder first."))?,
        };
        let waiting = connection
            .query_row(
                "SELECT id FROM scan_jobs
                 WHERE state = 'queued' AND kind = ?1 AND (?2 OR root_id = ?3)",
                (kind.as_str(), root.is_none(), place),
                |row| row.get(0),
            )
            .optional()?;
        if let Some(waiting) = waiting {
            return theirs(waiting);
        }
        let transaction = connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT INTO scan_jobs (root_id, kind, state, started_ns, origin)
             VALUES (?1, ?2, 'queued', ?3, ?4)",
            (place, kind.as_str(), platform::now_ns(), origin.as_str()),
        )?;
        let job = transaction.last_insert_rowid();
        // Usually nothing else waits, and then the answer already says that it runs.
        let first: bool = transaction.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM scan_jobs
                 WHERE state IN ('queued', 'paused') AND id <> ?1)",
            [job],
            |row| row.get(0),
        )?;
        let claimed = match live {
            None if first => Some(self.claim(&transaction, job, false)?),
            _ => None,
        };
        transaction.commit()?;
        if claimed.is_some() {
            *active = claimed;
        }
        self.changed.notify_all();
        Ok(job)
    }

    /// Runs `action` while nobody else uses the storage history.
    pub fn with_history<T>(&self, action: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
        let _only = lock(&self.history);
        action(&self.data)
    }

    /// Brings the storage history up to date. A problem with it must not stop anything else.
    pub fn record_history(&self, connection: &Connection) {
        if let Err(error) = self.with_history(|data| insights::record(data, connection)) {
            self.log.write(Event::Failed { code: error.code });
        }
    }

    fn work(&self, connection: &Connection) {
        let mut ended = Vec::new();
        let mut active = lock(&self.active);
        while !self.closing.load(Ordering::Acquire) {
            if let Some((job, task)) = active
                .as_mut()
                .and_then(|active| Some((active.job, active.task.take()?)))
            {
                drop(active);
                let started = Instant::now();
                self.run(connection, job, task);
                let done = Ended::load(connection, job, started.elapsed()).ok();
                if done.as_ref().is_some_and(Ended::is_finished_scan)
                    && let Err(error) = self.read_new_texts(connection)
                {
                    self.log.write(Event::Failed { code: error.code });
                }
                if done.as_ref().is_some_and(Ended::may_have_new_text)
                    && let Err(error) = self.prepare_meaning(connection)
                {
                    self.log.write(Event::Failed { code: error.code });
                }
                // After the next jobs are in the queue: writing the history can take a while, and in that
                // time it would look as if nothing was left to do.
                if done.as_ref().is_some_and(Ended::is_finished_scan) {
                    self.record_history(connection);
                    if let Err(error) = recent::after_scan(connection, &self.system) {
                        self.log.write(Event::Failed { code: error.code });
                    }
                }
                ended.extend(done.filter(|done| {
                    done.is_worth_telling() || self.damaged.load(Ordering::Acquire)
                }));
                self.automatic.ring();
                active = lock(&self.active);
                // Another job may have taken its place already.
                if active.as_ref().is_some_and(|active| active.job == job) {
                    *active = None;
                }
                continue;
            }
            if active.is_none() {
                match self.next(connection) {
                    Ok(Some(next)) => {
                        *active = Some(next);
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        if error.code == ErrorCode::IndexDamaged {
                            self.damaged.store(true, Ordering::Release);
                        }
                        self.log.write(Event::Failed { code: error.code });
                    }
                }
            }
            if active.is_none() && !ended.is_empty() {
                let damaged = self.damaged.load(Ordering::Acquire);
                let notice = notices::make(connection, &ended, damaged);
                if let (Some(notify), Some(notice)) = (&self.notify, notice) {
                    notify(notice);
                }
                ended.clear();
            }
            active = self
                .changed
                .wait(active)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// After a scan, the text of new and changed documents is read as a job of its own.
    fn read_new_texts(&self, connection: &Connection) -> Result<()> {
        let Some(reader) = &self.reader else {
            return Ok(());
        };
        if settings::is_on(connection, settings::CONTENTS)?
            && texts::anything_to_read(connection, reader.as_ref())?
        {
            Self::put_in_queue(connection, JobKind::Texts)?;
        }
        Ok(())
    }

    /// After documents were read, their vectors are made as a job of its own. If documents wait to be read,
    /// that comes first.
    fn prepare_meaning(&self, connection: &Connection) -> Result<()> {
        if let Some(model) = &self.meaning
            && meaning::anything_to_do(connection, model.as_ref())?
        {
            Self::put_in_queue(connection, JobKind::Meaning)?;
        }
        Ok(())
    }

    /// For jobs about every folder.
    fn put_in_queue(connection: &Connection, kind: JobKind) -> Result<()> {
        connection.execute(
            "INSERT INTO scan_jobs (root_id, kind, state, started_ns)
             SELECT min(r.id), ?1, 'queued', ?2 FROM scan_roots r
             WHERE NOT EXISTS (SELECT 1 FROM scan_jobs WHERE state = 'queued' AND kind = ?1)
             HAVING min(r.id) IS NOT NULL",
            (kind.as_str(), platform::now_ns()),
        )?;
        Ok(())
    }

    /// A thread for each job, because its priority goes away with it.
    fn run(&self, connection: &Connection, job: i64, task: Task) {
        let started = std::thread::Builder::new()
            .name("job".into())
            .spawn(move || match task {
                Task::Scan(scan) => scanner::run(&scan),
                Task::Copies(job) => copies::run(&job),
                Task::Texts(job, reader) => texts::run(&job, reader.as_ref()),
                Task::Meaning(job, model) => meaning::run(&job, model.as_ref()),
                Task::Moves(moves) => organise::run(&moves),
            });
        match started {
            Ok(thread) => drop(thread.join()),
            Err(_) => self.give_up(connection, job),
        }
    }

    fn give_up(&self, connection: &Connection, job: i64) {
        self.log.write(Event::Failed {
            code: ErrorCode::Internal,
        });
        let _ = connection.execute(
            "UPDATE scan_jobs SET state = 'failed', finished_ns = ?2 WHERE id = ?1",
            (job, platform::now_ns()),
        );
        let _ = connection.execute(
            "UPDATE scan_roots SET status = 'ready' WHERE status IN ('scanning', 'paused')",
            [],
        );
    }

    /// The job whose turn it is: the one that was paused when the app closed, then the longest waiting.
    fn next(&self, connection: &Connection) -> Result<Option<Active>> {
        while !self.damaged.load(Ordering::Acquire) {
            let next: Option<(i64, bool)> = connection
                .query_row(
                    "SELECT id, state = 'paused' FROM scan_jobs WHERE state IN ('queued', 'paused')
                     ORDER BY state = 'paused' DESC, id LIMIT 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((job, paused)) = next else {
                return Ok(None);
            };
            // Reads before it writes, so it takes its turn to write at once.
            let transaction =
                Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
            match self.claim(&transaction, job, paused) {
                Ok(active) => {
                    transaction.commit()?;
                    return Ok(Some(active));
                }
                Err(error) if error.code == ErrorCode::IndexDamaged => return Err(error),
                Err(_) => {
                    // One job that cannot start must not hold up the others.
                    drop(transaction);
                    if connection.execute(
                        "UPDATE scan_jobs SET state = 'failed', finished_ns = ?2 WHERE id = ?1",
                        (job, platform::now_ns()),
                    )? == 0
                    {
                        return Ok(None);
                    }
                }
            }
        }
        Ok(None)
    }

    /// Gives a waiting job its turn and collects what it needs.
    fn claim(&self, connection: &Connection, job: i64, paused: bool) -> Result<Active> {
        let (kind, root, path, volume): (String, i64, String, Option<String>) = connection
            .query_row(
                "SELECT j.kind, r.id, r.path, r.volume_id
                 FROM scan_jobs j JOIN scan_roots r ON r.id = j.root_id WHERE j.id = ?1",
                [job],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
        let state = if paused { "paused" } else { "running" };
        connection.execute(
            "UPDATE scan_jobs SET state = ?2, started_ns = ?3, finished_ns = NULL WHERE id = ?1",
            (job, state, platform::now_ns()),
        )?;
        // What an earlier try skipped is looked at again.
        connection.execute("DELETE FROM scan_errors WHERE job_id = ?1", [job])?;
        let control = Arc::new(Control::new(
            Arc::clone(&self.pace),
            kind != JobKind::Moves.as_str(),
        ));
        if paused {
            control.ask(Wish::Pause);
        }
        let (waiting, damaged, log) = (
            Arc::clone(&self.waiting),
            Arc::clone(&self.damaged),
            Arc::clone(&self.log),
        );
        let kind = JobKind::parse(&kind)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "That kind of job is not known."))?;
        let background = |waiting, damaged, log| {
            Box::new(Background {
                index: self.path.clone(),
                job,
                kind,
                control: Arc::clone(&control),
                waiting,
                damaged,
                log,
            })
        };
        let (root, task) = match kind {
            JobKind::Scan => {
                connection.execute(
                    "UPDATE scan_roots SET status = ?2 WHERE id = ?1",
                    (root, if paused { "paused" } else { "scanning" }),
                )?;
                let scan = Scan {
                    index: self.path.clone(),
                    job,
                    root,
                    root_path: path.into(),
                    volume,
                    policy: Policy::load(connection, root, &self.system, &self.data)?,
                    control: Arc::clone(&control),
                    waiting,
                    damaged,
                    log,
                };
                (Some(root), Task::Scan(Box::new(scan)))
            }
            JobKind::Copies => (None, Task::Copies(background(waiting, damaged, log))),
            JobKind::Texts => {
                let reader = self.reader.as_ref().ok_or_else(|| {
                    Error::new(ErrorCode::Internal, "There is no reader for documents.")
                })?;
                let job = background(waiting, damaged, log);
                (None, Task::Texts(job, Arc::clone(reader)))
            }
            JobKind::Meaning => {
                let model = self.meaning.as_ref().ok_or_else(|| {
                    Error::new(ErrorCode::Internal, "There is no search by meaning.")
                })?;
                let job = background(waiting, damaged, log);
                (None, Task::Meaning(job, Arc::clone(model)))
            }
            JobKind::Moves => {
                let moves = Organise {
                    job: *background(waiting, damaged, log),
                    data: self.data.clone(),
                    root,
                };
                (Some(root), Task::Moves(Box::new(moves)))
            }
        };
        Ok(Active {
            job,
            kind,
            root,
            control,
            task: Some(task),
        })
    }
}
