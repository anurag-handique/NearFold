//! Scans one approved folder: several threads list folders, one thread writes to the index.

mod pace;
mod walk;
mod writer;

pub use pace::{Limits, LookAround, Mode, Pace, Surroundings};
pub use walk::reason;

use crate::db;
use crate::error::{Error, Result};
use crate::log::{Event, Log};
use crate::platform::{self, Name};
use crate::policy::{self, Policy};
use crate::types::Hold;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Batches waiting for the writer. When full, listing waits, so memory stays bounded.
const QUEUE: usize = 64;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Run,
    Pause,
    Cancel,
    /// The app is closing.
    Interrupt,
}

/// How the rest of the app talks to a running scan.
pub struct Control {
    wish: Mutex<Wish>,
    changed: Condvar,
    pub pace: Arc<Pace>,
    pub files: AtomicI64,
    /// Known only while finding copies; below zero otherwise.
    pub total: AtomicI64,
    pub bytes: AtomicI64,
    pub skipped: AtomicI64,
    pub folder: Mutex<String>,
    /// Set after the final state is in the index.
    pub finished: AtomicBool,
    /// Set when the job should end, for code that cannot ask.
    pub stop: AtomicBool,
    /// Quiet hours and full-screen apps hold it. Files the person has just approved for moving are not.
    holdable: bool,
    /// Like `stop`, and also set during a pause, for work that is better started again than waited for.
    pub interrupt: AtomicBool,
    pub pauses: AtomicI64,
}

impl Control {
    pub fn new(pace: Arc<Pace>, holdable: bool) -> Self {
        Self {
            holdable,
            pace,
            wish: Mutex::new(Wish::Run),
            changed: Condvar::new(),
            files: AtomicI64::new(0),
            total: AtomicI64::new(-1),
            bytes: AtomicI64::new(0),
            skipped: AtomicI64::new(0),
            folder: Mutex::new(String::new()),
            finished: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            interrupt: AtomicBool::new(false),
            pauses: AtomicI64::new(0),
        }
    }

    pub fn wish(&self) -> Wish {
        *lock(&self.wish)
    }

    /// Asking twice is harmless, and a cancelled scan cannot be resumed.
    pub fn ask(&self, wish: Wish) {
        let mut current = lock(&self.wish);
        if matches!(*current, Wish::Run | Wish::Pause) {
            *current = wish;
        }
        if matches!(*current, Wish::Cancel | Wish::Interrupt) {
            self.stop.store(true, Ordering::Release);
        }
        if wish == Wish::Run {
            self.pace.let_through();
        }
        if *current == Wish::Pause {
            self.pauses.fetch_add(1, Ordering::Relaxed);
        }
        self.interrupt
            .store(*current != Wish::Run, Ordering::Release);
        self.changed.notify_all();
    }

    /// Why the job waits, although the person did not pause it.
    pub fn hold(&self) -> Option<Hold> {
        self.holdable.then(|| self.pace.hold()).flatten()
    }

    fn stopping(&self) -> bool {
        matches!(self.wish(), Wish::Cancel | Wish::Interrupt)
    }

    /// Waits while paused or held, and rests if the mode asks for it. Returns false when the job should stop.
    /// Never call it with a change to the index open.
    pub fn may_continue(&self) -> bool {
        let mut wish = lock(&self.wish);
        loop {
            wish = match *wish {
                Wish::Pause => self
                    .changed
                    .wait(wish)
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
                Wish::Run if self.hold().is_some() => {
                    self.changed
                        .wait_timeout(wish, pace::LOOK_EVERY)
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .0
                }
                _ => break,
            }
        }
        if *wish == Wish::Run
            && let Some(rest) = self.pace.rest()
        {
            let end = Instant::now() + rest;
            // Any other wish ends the rest at once.
            while *wish == Wish::Run {
                let left = end.saturating_duration_since(Instant::now());
                if left == Duration::ZERO {
                    break;
                }
                wish = self
                    .changed
                    .wait_timeout(wish, left)
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .0;
            }
            self.pace.rested();
        }
        // Read under the same lock as in `ask`, so a new wish is not lost.
        self.interrupt.store(*wish != Wish::Run, Ordering::Release);
        *wish == Wish::Run
    }

    /// For long work that is under way when quiet hours or a full-screen app begin: it stops as for a pause,
    /// and starts again when it may.
    pub fn stop_if_held(&self) {
        if self.hold().is_some() {
            let _wish = lock(&self.wish);
            self.pauses.fetch_add(1, Ordering::Relaxed);
            self.interrupt.store(true, Ordering::Release);
        }
    }
}

pub struct Scan {
    pub index: PathBuf,
    pub job: i64,
    pub root: i64,
    /// The approved path, as stored.
    pub root_path: PathBuf,
    pub volume: Option<String>,
    pub policy: Policy,
    pub control: Arc<Control>,
    /// Other threads waiting to write; the scan gives way to them between batches.
    pub waiting: Arc<AtomicUsize>,
    /// Set when the index turns out to be damaged.
    pub damaged: Arc<AtomicBool>,
    pub log: Arc<Log>,
}

#[derive(Debug)]
struct Item {
    name: Name,
    extension: String,
    size: i64,
    modified_ns: Option<i64>,
    created_ns: Option<i64>,
    attributes: u32,
    file_id: Option<Vec<u8>>,
}

/// What the listing threads tell the writer. A folder's messages arrive in this order, and a parent
/// always begins before its children.
enum Message {
    Begin {
        token: u32,
        parent: Option<u32>,
        path: Name,
    },
    Files {
        token: u32,
        items: Vec<Item>,
    },
    End {
        token: u32,
    },
    Skipped {
        path: Name,
        reason: &'static str,
        keep: Keep,
    },
}

/// Which existing entries must survive because they could not be checked.
enum Keep {
    Nothing,
    /// The folder at this path, and everything below it.
    Folder(Name),
    /// A single file.
    File {
        token: u32,
        name: Name,
    },
}

enum Outcome {
    Completed,
    Stopped,
    /// The drive or folder is not there, or is a different one.
    RootUnavailable,
}

/// Runs a scan to its end and records the result. Errors end the scan, never the app.
pub fn run(scan: &Scan) {
    let started = Instant::now();
    scan.log.write(Event::ScanStarted {
        job: scan.job,
        root: scan.root,
    });
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scan_root(scan)))
        .unwrap_or_else(|_| {
            Err(Error::new(
                crate::ErrorCode::Internal,
                "The scan stopped because of a fault in Nearfold.",
            ))
        });
    let state = match (&result, scan.control.wish()) {
        (Ok(Outcome::Completed), _) => "completed",
        (Ok(Outcome::Stopped), Wish::Interrupt) => "interrupted",
        (Ok(Outcome::Stopped), _) => "cancelled",
        (Ok(Outcome::RootUnavailable) | Err(_), _) => "failed",
    };
    if let Err(error) = &result {
        if error.code == crate::ErrorCode::IndexDamaged {
            scan.damaged.store(true, Ordering::Release);
        }
        scan.log.write(Event::Failed { code: error.code });
    }
    let available = !matches!(result, Ok(Outcome::RootUnavailable));
    if let Err(error) = record_end(scan, state, available) {
        // The next start finds the job unfinished and marks it interrupted.
        scan.log.write(Event::Failed { code: error.code });
    }
    scan.log.write(Event::ScanEnded {
        job: scan.job,
        state,
        files: scan.control.files.load(Ordering::Relaxed),
        skipped: scan.control.skipped.load(Ordering::Relaxed),
        ms: started.elapsed().as_millis(),
    });
    scan.control.finished.store(true, Ordering::Release);
}

fn record_end(scan: &Scan, state: &str, available: bool) -> Result<()> {
    let index = db::connect(&scan.index)?;
    let connection = index.unchecked_transaction()?;
    let now = platform::now_ns();
    let count = |value: &AtomicI64| value.load(Ordering::Relaxed);
    connection.execute(
        "UPDATE scan_jobs SET state = ?2, files_seen = ?3, bytes_seen = ?4, errors = ?5,
             finished_ns = ?6 WHERE id = ?1",
        (
            scan.job,
            state,
            count(&scan.control.files),
            count(&scan.control.bytes),
            count(&scan.control.skipped),
            now,
        ),
    )?;
    connection.execute(
        "UPDATE scan_roots SET status = ?2, last_scan_ns = iif(?3, ?4, last_scan_ns) WHERE id = ?1",
        (
            scan.root,
            if available { "ready" } else { "unavailable" },
            state == "completed",
            now,
        ),
    )?;
    connection.commit()?;
    Ok(())
}

/// A folder can be there and still give nothing back: no permission, or a network share that stopped
/// answering. A scan of it must not end as if the folder were simply empty.
fn check_listing(root: &Path) -> std::result::Result<(), &'static str> {
    let first = std::fs::read_dir(root).and_then(|mut entries| entries.next().transpose());
    match first {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            Err("permission_denied")
        }
        Err(_) => Err("root_unavailable"),
    }
}

fn scan_root(scan: &Scan) -> Result<Outcome> {
    let mut writer = writer::Writer::new(scan)?;
    let unavailable = |writer: &mut writer::Writer<'_>, reason| {
        let path = Name::new(scan.root_path.as_os_str());
        writer.note_skipped(&path, reason)?;
        writer.commit()?;
        Ok(Outcome::RootUnavailable)
    };
    let readable = || {
        policy::check_root(&scan.root_path, scan.volume.as_deref())
            .and_then(|root| check_listing(&root).map(|()| root))
    };
    let root = match readable() {
        Ok(root) => root,
        Err(reason) => return unavailable(&mut writer, reason),
    };

    let written = std::thread::scope(|scope| {
        let (sender, receiver) = crossbeam_channel::bounded(QUEUE);
        let walk = Arc::new(walk::Walk::new(root));
        for _ in 0..scan.control.pace.mode().threads() {
            let (walk, sender) = (Arc::clone(&walk), sender.clone());
            scope.spawn(move || walk.work(&scan.policy, &scan.control, &sender));
        }
        drop(sender);
        // If writing fails, dropping the receiver makes the listing threads stop.
        let written = writer.receive(&receiver);
        drop(receiver);
        if written.is_err() {
            scan.control.ask(Wish::Interrupt);
        }
        written
    });
    if written.is_err() || scan.control.stopping() {
        writer.commit()?;
        written?;
        return Ok(Outcome::Stopped);
    }
    // A drive removed during the scan makes its folders look empty or gone. Believe the scan only
    // if the root is still the same one now, and can still be listed.
    if let Err(reason) = readable() {
        return unavailable(&mut writer, reason);
    }
    writer.finish()?;
    Ok(Outcome::Completed)
}
