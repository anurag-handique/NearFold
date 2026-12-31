//! Real folders, watched by the real system.

use nearfold_watch::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

struct Setup {
    watcher: Watcher,
    top: PathBuf,
    temp: tempfile::TempDir,
}

/// Long enough for a busy check machine.
const LONG: Duration = Duration::from_secs(20);

impl Setup {
    fn new(prepare: impl FnOnce(&Path)) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(temp.path()).unwrap().join("top");
        fs::create_dir(&top).unwrap();
        prepare(&top);
        let timing = Timing {
            quiet: Duration::from_millis(100),
            gap: Duration::ZERO,
            ..Timing::default()
        };
        let mut watcher = Watcher::new(Box::new(System), timing);
        let ignore = Ignore {
            folders: vec![top.join("data")],
            folder_names: vec!["node_modules".into()],
            extensions: vec!["tmp".into()],
        };
        watcher.watch(1, &top, ignore, Instant::now());
        let mut setup = Self { watcher, top, temp };
        assert!(setup.scan(LONG), "the first scan");
        assert_eq!(setup.status(), Status::Watching);
        setup.settle();
        setup
    }

    /// Waits until a scan is due and pretends to run it.
    fn scan(&mut self, longest: Duration) -> bool {
        let end = Instant::now() + longest;
        let bell = self.watcher.bell();
        while Instant::now() < end {
            if !self.watcher.due(Instant::now()).is_empty() {
                self.watcher.finished(1, CheckEnd::Complete, Instant::now());
                return true;
            }
            let next = self.watcher.next(Instant::now());
            bell.wait(next.min(Duration::from_millis(50)));
        }
        false
    }

    fn settle(&mut self) {
        while self.scan(Duration::from_millis(700)) {}
    }

    fn status(&mut self) -> Status {
        self.watcher.status(1, Instant::now()).unwrap()
    }

    #[track_caller]
    fn noticed(&mut self, what: &str) {
        assert!(self.scan(LONG), "{what}");
        self.settle();
    }

    #[track_caller]
    fn silent(&mut self, what: &str) {
        assert!(!self.scan(Duration::from_millis(700)), "{what}");
    }
}

#[test]
fn every_kind_of_change_is_noticed() {
    let mut setup = Setup::new(|top| fs::create_dir_all(top.join("a/b")).unwrap());
    let top = setup.top.clone();
    setup.silent("nothing happened");
    fs::write(top.join("a/b/new.txt"), "1").unwrap();
    setup.noticed("a new file, two folders down");
    fs::write(top.join("a/b/new.txt"), "12").unwrap();
    setup.noticed("a changed file");
    fs::rename(top.join("a/b/new.txt"), top.join("a/हिसाब.txt")).unwrap();
    setup.noticed("a moved file");
    let file = fs::File::options()
        .write(true)
        .open(top.join("a/हिसाब.txt"))
        .unwrap();
    file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    drop(file);
    setup.noticed("another date");
    fs::remove_file(top.join("a/हिसाब.txt")).unwrap();
    setup.noticed("a deleted file");
    let before = fs::read_dir(&top).unwrap().count();
    setup.silent("reading is no change");
    assert_eq!(before, 1);
}

#[test]
fn folders_that_come_and_move_are_watched_too() {
    let mut setup = Setup::new(|_| ());
    let top = setup.top.clone();
    let outside = setup.temp.path().join("outside");
    fs::create_dir_all(outside.join("deep/er")).unwrap();
    fs::create_dir_all(top.join("one/two")).unwrap();
    setup.noticed("new folders");
    fs::write(top.join("one/two/a.txt"), "1").unwrap();
    setup.noticed("a file in a new folder");
    fs::rename(&outside, top.join("inside")).unwrap();
    setup.noticed("a folder moved in");
    fs::write(top.join("inside/deep/er/a.txt"), "1").unwrap();
    setup.noticed("a file in the folder that was moved in");
    fs::rename(top.join("one"), top.join("three")).unwrap();
    setup.noticed("a new name");
    fs::write(top.join("three/two/a.txt"), "12").unwrap();
    setup.noticed("a file in the renamed folder");
    fs::rename(top.join("three"), &outside).unwrap();
    setup.noticed("a folder moved out");
    fs::write(outside.join("two/a.txt"), "123").unwrap();
    setup.silent("it is not inside any more");
    fs::remove_dir_all(top.join("inside")).unwrap();
    setup.noticed("a deleted folder");
}

#[test]
fn what_a_scan_skips_leads_to_no_scan() {
    let mut setup = Setup::new(|top| {
        for folder in ["data", "a/node_modules/x"] {
            fs::create_dir_all(top.join(folder)).unwrap();
        }
    });
    let top = setup.top.clone();
    fs::write(top.join("data/index.db"), "1").unwrap();
    setup.silent("Nearfold's own data");
    fs::write(top.join("a/node_modules/x/y.js"), "1").unwrap();
    setup.silent("a skipped folder");
    fs::write(top.join("a/b.tmp"), "1").unwrap();
    setup.silent("a skipped type");
    fs::write(top.join("a/b.txt"), "1").unwrap();
    setup.noticed("anything else");
}

#[test]
fn very_many_changes_at_once_are_noticed() {
    let mut setup = Setup::new(|_| ());
    let top = setup.top.clone();
    for folder in 0..50 {
        let folder = top.join(folder.to_string());
        fs::create_dir(&folder).unwrap();
        for file in 0..60 {
            fs::write(folder.join(file.to_string()), "1").unwrap();
        }
    }
    setup.noticed("many files");
    fs::write(top.join("49/59"), "12").unwrap();
    setup.noticed("one more afterwards");
}

#[test]
fn a_folder_that_is_deleted_is_said_to_be_gone() {
    let mut setup = Setup::new(|_| ());
    fs::remove_dir(&setup.top).unwrap();
    let end = Instant::now() + LONG;
    while setup.status() == Status::Watching && Instant::now() < end {
        sleep(Duration::from_millis(20));
    }
    assert_eq!(setup.status(), Status::FromTimeToTime(Ended::Gone));
}

#[test]
fn a_pause_lets_go() {
    let mut setup = Setup::new(|_| ());
    setup.watcher.pause();
    fs::write(setup.top.join("a.txt"), "1").unwrap();
    setup.silent("paused");
    // Windows refuses this while something below the folder is open.
    let away = setup.temp.path().with_extension("away");
    let end = Instant::now() + LONG;
    while fs::rename(setup.temp.path(), &away).is_err() {
        assert!(Instant::now() < end, "still open");
        sleep(Duration::from_millis(20));
    }
    fs::rename(&away, setup.temp.path()).unwrap();
    setup.watcher.resume(Instant::now());
    setup.noticed("everything since the pause");
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let elsewhere = tempfile::tempdir().unwrap();
    let mut setup = Setup::new(|top| {
        std::os::unix::fs::symlink(elsewhere.path(), top.join("link")).unwrap();
        std::os::unix::fs::symlink(top, top.join("loop")).unwrap();
    });
    fs::write(elsewhere.path().join("a.txt"), "1").unwrap();
    setup.silent("outside the folder");
}
