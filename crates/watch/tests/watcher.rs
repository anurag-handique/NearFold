//! The timing, with a source and a clock of our own.

use nearfold_watch::*;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
struct Fake {
    reports: Arc<Mutex<Vec<Report>>>,
    stopped: Arc<Mutex<usize>>,
}

struct Guard(Arc<Mutex<usize>>);

impl Drop for Guard {
    fn drop(&mut self) {
        *self.0.lock().unwrap() += 1;
    }
}

impl Source for Fake {
    fn start(&self, _: &Path, _: &Ignore, report: Report) -> Box<dyn Send> {
        self.reports.lock().unwrap().push(report);
        Box::new(Guard(self.stopped.clone()))
    }
}

impl Fake {
    fn last(&self, tell: impl FnOnce(&Report)) {
        tell(self.reports.lock().unwrap().last().unwrap());
    }
    fn starts(&self) -> usize {
        self.reports.lock().unwrap().len()
    }
}

struct Setup {
    fake: Fake,
    watcher: Watcher,
    start: Instant,
}

const NONE: [i64; 0] = [];

impl Setup {
    fn new() -> Self {
        let fake = Fake::default();
        let mut watcher = Watcher::new(Box::new(fake.clone()), Timing::default());
        let start = Instant::now();
        watcher.watch(1, Path::new("x"), Ignore::default(), start);
        Self {
            fake,
            watcher,
            start,
        }
    }
    /// Ready, and the first scan took a second.
    fn scanned() -> Self {
        let mut setup = Self::new();
        setup.fake.last(Report::ready);
        assert_eq!(setup.due(0), [1]);
        setup.finished(CheckEnd::Complete, 1);
        setup
    }
    fn at(&self, seconds: u64) -> Instant {
        self.start + Duration::from_secs(seconds)
    }
    fn due(&mut self, seconds: u64) -> Vec<i64> {
        self.watcher.due(self.at(seconds))
    }
    fn finished(&mut self, end: CheckEnd, seconds: u64) {
        self.watcher.finished(1, end, self.at(seconds));
    }
    fn next(&mut self, seconds: u64) -> u64 {
        self.watcher.next(self.at(seconds)).as_secs()
    }
    fn status(&mut self, seconds: u64) -> Status {
        self.watcher.status(1, self.at(seconds)).unwrap()
    }
}

#[test]
fn a_scan_is_due_once_every_change_is_noticed() {
    let mut setup = Setup::new();
    assert_eq!(setup.due(0), NONE);
    assert_eq!(setup.status(0), Status::Starting);
    setup.fake.last(Report::ready);
    assert_eq!(setup.due(1), [1]);
    assert_eq!(setup.status(1), Status::Watching);
    assert_eq!(setup.due(2), NONE, "it is being scanned");
}

#[test]
fn a_source_that_never_answers_does_not_stop_the_scans() {
    let mut setup = Setup::new();
    assert_eq!(setup.next(0), 15 * 60);
    assert_eq!(setup.due(15 * 60), [1]);
}

#[test]
fn changes_wait_for_quiet_but_not_for_ever() {
    let mut setup = Setup::scanned();
    setup.fake.last(Report::changed);
    assert_eq!(setup.due(100), NONE);
    assert_eq!(setup.next(100), 2);
    assert_eq!(setup.due(102), [1]);
    setup.finished(CheckEnd::Complete, 103);
    for second in 200..230 {
        setup.fake.last(Report::changed);
        assert_eq!(setup.due(second), NONE, "{second}");
    }
    setup.fake.last(Report::changed);
    assert_eq!(setup.due(230), [1]);
}

#[test]
fn a_change_during_a_scan_leads_to_another_one_after_a_pause() {
    let mut setup = Setup::scanned();
    setup.fake.last(Report::changed);
    setup.due(100);
    assert_eq!(setup.due(102), [1]);
    setup.fake.last(Report::changed);
    // Ten times as long as the scan took.
    setup.finished(CheckEnd::Complete, 122);
    assert_eq!(setup.due(321), NONE);
    assert_eq!(setup.due(322), [1]);
}

#[test]
fn a_quiet_folder_is_scanned_now_and_then() {
    let mut setup = Setup::scanned();
    assert_eq!(setup.next(1), 6 * 60 * 60);
    setup.fake.last(|report| report.ended(Ended::NotSupported));
    assert_eq!(setup.status(2), Status::FromTimeToTime(Ended::NotSupported));
    assert_eq!(setup.due(31), [1], "something may have been missed");
    setup.finished(CheckEnd::Complete, 32);
    assert_eq!(setup.next(32), 15 * 60);
    assert_eq!(setup.due(32 + 15 * 60), [1]);
    assert_eq!(setup.fake.starts(), 1);
}

#[test]
fn a_source_that_fails_is_tried_again_less_and_less_often() {
    let mut setup = Setup::new();
    setup.fake.last(|report| report.ended(Ended::TooMany));
    assert_eq!(setup.due(0), [1], "the start of the app");
    setup.finished(CheckEnd::Complete, 1);
    let mut now = 0;
    for (tries, minutes) in [(2, 1), (3, 2), (4, 4), (5, 8)] {
        now += 60 * minutes;
        setup.due(now - 1);
        assert_eq!(setup.fake.starts(), tries - 1);
        setup.due(now);
        assert_eq!(setup.fake.starts(), tries);
        setup.fake.last(|report| report.ended(Ended::TooMany));
        setup.status(now);
        setup.finished(CheckEnd::Complete, now);
    }
}

#[test]
fn a_panic_in_the_source_is_noticed() {
    let mut setup = Setup::scanned();
    setup.fake.reports.lock().unwrap().clear();
    assert_eq!(setup.status(2), Status::FromTimeToTime(Ended::Failed));
}

#[test]
fn a_missing_drive_is_let_go_and_tried_again() {
    let mut setup = Setup::new();
    setup.fake.last(Report::ready);
    assert_eq!(setup.due(0), [1]);
    setup.finished(CheckEnd::Unavailable, 1);
    assert_eq!(*setup.fake.stopped.lock().unwrap(), 1);
    assert_eq!(setup.status(1), Status::FromTimeToTime(Ended::Gone));
    assert_eq!(setup.due(60), NONE);
    assert_eq!(setup.due(61), [1]);
    assert_eq!(setup.fake.starts(), 2);
    setup.finished(CheckEnd::Unavailable, 62);
    assert_eq!(setup.next(62), 120);
}

#[test]
fn a_cancelled_scan_does_not_start_again_at_once() {
    let mut setup = Setup::new();
    setup.fake.last(Report::ready);
    assert_eq!(setup.due(0), [1]);
    setup.finished(CheckEnd::Cancelled, 1);
    assert_eq!(setup.due(600), NONE);
    assert_eq!(setup.due(901), [1]);
}

#[test]
fn a_pause_lets_go_of_the_folder_and_ends_with_a_scan() {
    let mut setup = Setup::scanned();
    setup.watcher.pause();
    assert_eq!(*setup.fake.stopped.lock().unwrap(), 1);
    setup.fake.last(Report::changed);
    assert_eq!(setup.due(100_000), NONE);
    assert_eq!(setup.status(100_000), Status::Paused);
    let now = setup.at(100_000);
    setup.watcher.resume(now);
    assert_eq!(setup.fake.starts(), 2);
    setup.fake.last(Report::ready);
    assert_eq!(setup.due(100_000), [1]);
}

#[test]
fn nothing_is_watched_unasked_and_stopping_is_final() {
    let mut watcher = Watcher::default();
    assert!(watcher.due(Instant::now()).is_empty());
    let mut setup = Setup::scanned();
    setup.watcher.stop_watching(1);
    assert_eq!(*setup.fake.stopped.lock().unwrap(), 1);
    setup.fake.last(Report::changed);
    assert_eq!(setup.due(1_000_000), NONE);
}

#[test]
fn news_wakes_the_waiting_thread() {
    let setup = Setup::new();
    let bell = setup.watcher.bell();
    let started = Instant::now();
    let waiting = std::thread::spawn(move || bell.wait(Duration::from_secs(60)));
    setup.fake.last(Report::ready);
    waiting.join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(30));
}
