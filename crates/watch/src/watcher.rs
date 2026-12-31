//! Decides when a watched folder has to be scanned.

use crate::{Ignore, System};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Reports changes below a folder. Tests supply their own.
pub trait Source: Send {
    /// Returns at once and reports from another thread. Dropping the result ends it.
    fn start(&self, folder: &Path, ignore: &Ignore, report: Report) -> Box<dyn Send>;
}

/// Why a folder is no longer watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The folder was moved or deleted, or its drive is not there.
    Gone,
    /// A network or removable drive. The first reports changes unreliably, and watching the second would
    /// keep it from being ejected.
    NotSupported,
    /// The system does not watch more folders at once (Linux).
    TooMany,
    Failed,
}

#[derive(Debug, Default, Clone, Copy)]
struct News {
    ready: bool,
    changed: bool,
    ended: Option<Ended>,
}

#[derive(Default)]
struct Inbox {
    news: BTreeMap<u64, News>,
    rung: bool,
}

#[derive(Default)]
struct Shared {
    inbox: Mutex<Inbox>,
    bell: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How a [`Source`] says what happened. Holds no path, and any number of changes takes the same memory.
pub struct Report {
    shared: Arc<Shared>,
    token: u64,
}

impl Report {
    /// From now on every change is reported.
    pub fn ready(&self) {
        self.tell(|news| news.ready = true);
    }

    /// Something changed, or changes may have been missed.
    pub fn changed(&self) {
        self.tell(|news| news.changed = true);
    }

    /// Nothing more will be reported. Only the first reason counts.
    pub fn ended(&self, why: Ended) {
        self.tell(|news| news.ended = news.ended.or(Some(why)));
    }

    fn tell(&self, change: impl FnOnce(&mut News)) {
        let mut inbox = self.shared.lock();
        // Nobody asks about a source that was stopped.
        if let Some(news) = inbox.news.get_mut(&self.token) {
            change(news);
            inbox.rung = true;
            self.shared.bell.notify_all();
        }
    }
}

impl Drop for Report {
    /// Also after a panic in the source's thread, so that the folder is still scanned now and then.
    fn drop(&mut self) {
        self.ended(Ended::Failed);
    }
}

/// Lets a thread sleep until there is news.
#[derive(Clone)]
pub struct Bell(Arc<Shared>);

impl Bell {
    /// Waits for news, for [`Self::ring`] or for the time to pass.
    pub fn wait(&self, longest: Duration) {
        let inbox = self.0.lock();
        let (mut inbox, _) = self
            .0
            .bell
            .wait_timeout_while(inbox, longest, |inbox| !inbox.rung)
            .unwrap_or_else(PoisonError::into_inner);
        inbox.rung = false;
    }

    /// For example after a scan has ended, or when the app closes.
    pub fn ring(&self) {
        self.0.lock().rung = true;
        self.0.bell.notify_all();
    }
}

/// Starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Timing {
    /// A scan waits until nothing has changed for this long,
    pub quiet: Duration,
    /// but not longer than this after the first change.
    pub longest_wait: Duration,
    /// Between two scans of a folder. At least ten times as long as the last scan took.
    pub gap: Duration,
    /// How often a folder is scanned that the system does not watch.
    pub unwatched: Duration,
    /// How often a watched folder is scanned anyway, in case the system missed something.
    pub watched: Duration,
    /// After a failure. Doubles each time, up to an hour.
    pub retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        let minutes = |minutes: u64| Duration::from_secs(60 * minutes);
        Self {
            quiet: Duration::from_secs(2),
            longest_wait: Duration::from_secs(30),
            gap: Duration::from_secs(30),
            unwatched: minutes(15),
            watched: minutes(6 * 60),
            retry: minutes(1),
        }
    }
}

const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);

/// How a scan ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckEnd {
    Complete,
    /// The person stopped it. It is not started again at once.
    Cancelled,
    /// It did not get to the end.
    Failed,
    /// The folder or its drive is not there.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Paused,
    /// Not yet sure that every change is noticed.
    Starting,
    Watching,
    /// Scanned from time to time instead, because of this.
    FromTimeToTime(Ended),
}

struct Folder {
    path: PathBuf,
    ignore: Ignore,
    token: u64,
    /// Watching ends when this is dropped.
    source: Option<Box<dyn Send>>,
    status: Status,
    ready_since: Option<Instant>,
    restart_at: Option<Instant>,
    restarts: u32,
    /// A scan is needed whether or not something is reported.
    owed: bool,
    /// The first and the last change since the last scan began.
    changed: Option<(Instant, Instant)>,
    checking: Option<Instant>,
    not_before: Option<Instant>,
    next_timed: Instant,
    failures: u32,
}

/// Knows the watched folders. It starts no scan itself: the app asks [`Self::due`] and reports back with
/// [`Self::finished`]. Every method takes the time, so that tests need not wait.
pub struct Watcher {
    source: Box<dyn Source>,
    timing: Timing,
    shared: Arc<Shared>,
    folders: BTreeMap<i64, Folder>,
    paused: bool,
    last_token: u64,
}

impl Default for Watcher {
    fn default() -> Self {
        Self::new(Box::new(System), Timing::default())
    }
}

impl Watcher {
    pub fn new(source: Box<dyn Source>, timing: Timing) -> Self {
        Self {
            source,
            timing,
            shared: Arc::default(),
            folders: BTreeMap::new(),
            paused: false,
            last_token: 0,
        }
    }

    pub fn bell(&self) -> Bell {
        Bell(self.shared.clone())
    }

    /// Watches an approved folder. A scan is due as soon as every change is noticed. Call it again when
    /// the skip rules change.
    pub fn watch(&mut self, id: i64, path: &Path, ignore: Ignore, now: Instant) {
        let checking = self.folders.remove(&id).and_then(|old| {
            self.shared.lock().news.remove(&old.token);
            old.checking
        });
        let folder = Folder {
            path: path.to_owned(),
            ignore,
            token: 0,
            source: None,
            status: Status::Paused,
            ready_since: None,
            restart_at: None,
            restarts: 0,
            owed: false,
            changed: None,
            checking,
            not_before: None,
            // Also covers a source that never answers.
            next_timed: now + self.timing.unwatched,
            failures: 0,
        };
        self.folders.insert(id, folder);
        if !self.paused {
            self.start(id);
        }
    }

    pub fn stop_watching(&mut self, id: i64) {
        if let Some(folder) = self.folders.remove(&id) {
            self.shared.lock().news.remove(&folder.token);
        }
    }

    /// Lets go of every folder, so that a drive can be ejected.
    pub fn pause(&mut self) {
        self.paused = true;
        for folder in self.folders.values_mut() {
            self.shared.lock().news.remove(&folder.token);
            folder.source = None;
            folder.restart_at = None;
            folder.status = Status::Paused;
        }
    }

    /// A scan is due for every folder, because nothing was noticed meanwhile.
    pub fn resume(&mut self, now: Instant) {
        if !std::mem::take(&mut self.paused) {
            return;
        }
        let ids: Vec<i64> = self.folders.keys().copied().collect();
        for id in ids {
            self.start(id);
            if let Some(folder) = self.folders.get_mut(&id) {
                folder.next_timed = now + self.timing.unwatched;
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn status(&mut self, id: i64, now: Instant) -> Option<Status> {
        self.read_news(now);
        self.folders.get(&id).map(|folder| folder.status)
    }

    /// The folders to scan now. Each one counts as being scanned until [`Self::finished`] is called, which
    /// the app must do also when it could not start the scan.
    pub fn due(&mut self, now: Instant) -> Vec<i64> {
        self.read_news(now);
        if self.paused {
            return Vec::new();
        }
        let restart: Vec<i64> = self
            .folders
            .iter()
            .filter(|(_, folder)| folder.restart_at.is_some_and(|at| at <= now))
            .map(|(id, _)| *id)
            .collect();
        for id in restart {
            self.start(id);
        }
        let mut due = Vec::new();
        for (id, folder) in &mut self.folders {
            if folder.checking.is_none() && folder.due_at(&self.timing, now) <= now {
                folder.checking = Some(now);
                folder.changed = None;
                folder.owed = false;
                due.push(*id);
            }
        }
        due
    }

    /// Call it for every scan of a watched folder that [`Self::due`] asked for.
    pub fn finished(&mut self, id: i64, end: CheckEnd, now: Instant) {
        self.read_news(now);
        let timing = &self.timing;
        let Some(folder) = self.folders.get_mut(&id) else {
            return;
        };
        let took = folder
            .checking
            .take()
            .map_or(Duration::ZERO, |start| now.saturating_duration_since(start));
        folder.not_before = Some(now + timing.gap.max(took * 10));
        folder.failures = match end {
            CheckEnd::Complete | CheckEnd::Cancelled => 0,
            CheckEnd::Failed | CheckEnd::Unavailable => folder.failures + 1,
        };
        folder.next_timed = now
            + match end {
                CheckEnd::Complete if folder.status == Status::Watching => timing.watched,
                CheckEnd::Complete | CheckEnd::Cancelled => timing.unwatched,
                CheckEnd::Failed | CheckEnd::Unavailable => backoff(timing.retry, folder.failures),
            };
        // On Windows the open folder of a drive that went away stays silent for ever.
        if end == CheckEnd::Unavailable && folder.source.take().is_some() {
            self.shared.lock().news.remove(&folder.token);
            folder.status = Status::FromTimeToTime(Ended::Gone);
            folder.restart_at = Some(folder.next_timed);
        }
    }

    /// How long nothing needs to be done unless there is news.
    pub fn next(&mut self, now: Instant) -> Duration {
        self.read_news(now);
        if self.paused {
            return LONGEST_RETRY;
        }
        self.folders
            .values()
            .flat_map(|folder| {
                let due = folder
                    .checking
                    .is_none()
                    .then(|| folder.due_at(&self.timing, now));
                [due, folder.restart_at]
            })
            .flatten()
            .map(|at| at.saturating_duration_since(now))
            .min()
            .unwrap_or(LONGEST_RETRY)
    }

    fn start(&mut self, id: i64) {
        let Some(folder) = self.folders.get_mut(&id) else {
            return;
        };
        self.last_token += 1;
        let mut inbox = self.shared.lock();
        inbox.news.remove(&folder.token);
        inbox.news.insert(self.last_token, News::default());
        drop(inbox);
        folder.token = self.last_token;
        folder.status = Status::Starting;
        folder.ready_since = None;
        folder.restart_at = None;
        let report = Report {
            shared: self.shared.clone(),
            token: self.last_token,
        };
        folder.source = Some(self.source.start(&folder.path, &folder.ignore, report));
    }

    fn read_news(&mut self, now: Instant) {
        for folder in self.folders.values_mut() {
            let news = match self.shared.lock().news.get_mut(&folder.token) {
                Some(news) => std::mem::take(news),
                None => continue,
            };
            if news.ready {
                folder.status = Status::Watching;
                folder.ready_since = Some(now);
                folder.owed = true;
            }
            if news.changed {
                let first = folder.changed.map_or(now, |(first, _)| first);
                folder.changed = Some((first, now));
            }
            if let Some(why) = news.ended {
                self.shared.lock().news.remove(&folder.token);
                folder.source = None;
                folder.status = Status::FromTimeToTime(why);
                if let Some(since) = folder.ready_since.take() {
                    folder.owed = true;
                    if now.saturating_duration_since(since) > LONGEST_RETRY {
                        folder.restarts = 0;
                    }
                }
                folder.restarts += 1;
                folder.restart_at = (why != Ended::NotSupported)
                    .then(|| now + backoff(self.timing.retry, folder.restarts));
                folder.next_timed = folder.next_timed.min(now + self.timing.unwatched);
                // Nothing tells of changes yet, and this may be the start of the app.
                folder.owed |= folder.restarts == 1;
            }
        }
    }
}

impl Folder {
    fn due_at(&self, timing: &Timing, now: Instant) -> Instant {
        let mut at = self.next_timed;
        if let Some((first, last)) = self.changed {
            at = at.min((last + timing.quiet).min(first + timing.longest_wait));
        }
        if self.owed {
            at = at.min(now);
        }
        self.not_before.map_or(at, |earliest| at.max(earliest))
    }
}

/// Doubles with each failure, counted from 1.
fn backoff(first: Duration, failures: u32) -> Duration {
    first
        .saturating_mul(1 << failures.saturating_sub(1).min(16))
        .min(LONGEST_RETRY)
}
