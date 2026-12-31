//! Scans that start by themselves, recent files and former places. Only made-up files, in temporary folders.

mod common;

use common::*;
use nearfold_core::{
    AutomaticStatus, Engine, ExclusionKind, HeldScan, JobState, Launcher, Parts, RecentKind,
    ScanJob, SystemFolders, Time, WatchState, WatchTiming, WhereNow,
};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

const HOUR: i64 = 3600;

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn jobs(engine: &Engine) -> Vec<ScanJob> {
    engine
        .with(|index| index.list_scan_jobs(None))
        .unwrap()
        .items
}

fn status(engine: &Engine) -> AutomaticStatus {
    engine.with(|index| index.automatic_status()).unwrap()
}

fn set(engine: &Engine, key: &str, value: &str) {
    engine.with(|index| index.set_setting(key, value)).unwrap();
}

fn with(parts: Parts) -> Setup {
    let temp = tempfile::tempdir().unwrap();
    let files = temp.path().join("files");
    fs::create_dir(&files).unwrap();
    let engine =
        Engine::open_with(&temp.path().join("data"), SystemFolders::default(), parts).unwrap();
    Setup {
        engine,
        temp,
        files,
    }
}

fn quick() -> Parts {
    Parts {
        watch_timing: Some(WatchTiming {
            quiet: Duration::from_millis(50),
            gap: Duration::from_millis(50),
            ..WatchTiming::default()
        }),
        ..Parts::default()
    }
}

/// A clock that only moves when told to, and a way to have the schedule look at it.
fn clock() -> (Arc<AtomicI64>, Parts) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let time = Arc::new(AtomicI64::new(now.as_secs() as i64));
    let read = Arc::clone(&time);
    let parts = Parts {
        clock: Some(Arc::new(move || Time {
            utc: read.load(Ordering::SeqCst),
            offset: 0,
        })),
        ..Parts::default()
    };
    (time, parts)
}

fn later(engine: &Engine, clock: &AtomicI64, seconds: i64) {
    clock.fetch_add(seconds, Ordering::SeqCst);
    // Any change of settings makes it look.
    set(engine, "appearance.theme", "dark");
    std::thread::sleep(Duration::from_millis(150));
}

#[test]
fn a_watched_folder_is_scanned_when_it_changes_and_only_then() {
    let setup = with(quick());
    setup.write("one.txt", "1");
    let root = setup.add();
    assert!(!root.watched);
    std::thread::sleep(Duration::from_millis(200));
    assert!(jobs(&setup.engine).is_empty(), "nothing starts unasked");

    let watched = setup
        .engine
        .with(|index| index.set_watched(root.id, true))
        .unwrap();
    assert!(watched.watched);
    until("watching finds what is there", || {
        (setup.names("one") == ["one.txt"]).then_some(())
    });
    until("it watches", || {
        (status(&setup.engine).folders.first()?.state == WatchState::Watching).then_some(())
    });
    setup.write("two.txt", "2");
    until("a new file is found", || {
        (setup.names("two") == ["two.txt"]).then_some(())
    });
    // The index was written to all the time, beside the folder, and that must not start scans.
    until("it is quiet", || {
        jobs(&setup.engine)
            .iter()
            .all(|job| job.state == JobState::Completed)
            .then_some(())
    });
    std::thread::sleep(Duration::from_millis(300));
    let before = jobs(&setup.engine);
    assert!(before.iter().all(|job| job.automatic));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(
        jobs(&setup.engine).len(),
        before.len(),
        "a scan led to a scan"
    );

    setup
        .engine
        .with(|index| index.set_watched(root.id, false))
        .unwrap();
    until("it stops", || {
        status(&setup.engine).folders.is_empty().then_some(())
    });
    setup.write("three.txt", "3");
    std::thread::sleep(Duration::from_millis(500));
    assert!(setup.names("three").is_empty());
}

#[test]
fn a_data_folder_inside_the_watched_one_starts_no_scans() {
    let setup = with(quick());
    setup.write("one.txt", "1");
    // The approved folder holds the data folder too.
    let root = setup
        .engine
        .with(|index| index.add_root(setup.temp.path()))
        .unwrap();
    setup
        .engine
        .with(|index| index.set_watched(root.id, true))
        .unwrap();
    until("found", || (setup.names("one").len() == 1).then_some(()));
    std::thread::sleep(Duration::from_millis(500));
    let before = jobs(&setup.engine).len();
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(jobs(&setup.engine).len(), before);
}

#[test]
fn while_paused_nothing_starts_and_afterwards_it_catches_up() {
    let setup = with(quick());
    let root = setup.add();
    let engine = &setup.engine;
    engine
        .with(|index| index.set_watched(root.id, true))
        .unwrap();
    until("first scan", || {
        (jobs(engine).first()?.state == JobState::Completed).then_some(())
    });
    engine.with(|index| index.pause_automatic(None)).unwrap();
    until("paused", || {
        let status = status(engine);
        (status.paused && status.folders[0].state == WatchState::Paused).then_some(())
    });
    assert_eq!(status(engine).paused_until_ms, None);
    setup.write("new.txt", "new");
    std::thread::sleep(Duration::from_millis(500));
    assert!(setup.names("new").is_empty());
    // The person can always scan.
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    setup.write("later.txt", "later");
    engine.with(|index| index.resume_automatic()).unwrap();
    until("caught up", || {
        (setup.names("later").len() == 1).then_some(())
    });
    for wrong in [0, 7 * 24 * 60 + 1] {
        assert!(
            engine
                .with(|index| index.pause_automatic(Some(wrong)))
                .is_err()
        );
    }
}

#[test]
fn a_scheduled_scan_comes_at_its_time_and_waits_while_paused() {
    let (time, parts) = clock();
    let setup = with(parts);
    let engine = &setup.engine;
    setup.write("one.txt", "1");
    setup.add();
    set(engine, "scan.schedule", "hours:2");
    later(engine, &time, 200);
    assert!(jobs(engine).is_empty(), "switching it on starts nothing");
    let next = status(engine).next_ms.unwrap() / 1000;
    assert_eq!(next, time.load(Ordering::SeqCst) - 200 + 2 * HOUR);

    later(engine, &time, 2 * HOUR);
    assert_eq!(status(engine).held, Some(HeldScan::Settling));
    later(engine, &time, 200);
    let job = until("the scan", || jobs(engine).first().cloned());
    assert!(job.automatic);
    until("found", || (setup.names("one").len() == 1).then_some(()));
    until("done", || {
        let status = status(engine);
        (!status.running && status.next_ms.is_some()).then_some(())
    });

    engine
        .with(|index| index.pause_automatic(Some(3 * 60)))
        .unwrap();
    later(engine, &time, 2 * HOUR + 1);
    later(engine, &time, 200);
    assert_eq!(status(engine).held, Some(HeldScan::Paused));
    assert_eq!(jobs(engine).len(), 1);
    later(engine, &time, HOUR);
    later(engine, &time, 200);
    until("the pause is over", || {
        (jobs(engine).len() == 2).then_some(())
    });
    assert!(!status(engine).paused);
    set(engine, "scan.schedule", "off");
    until("off", || (!status(engine).scheduled).then_some(()));
}

#[test]
fn a_scan_the_person_cancels_is_not_repeated_before_the_next_time() {
    let (time, parts) = clock();
    let setup = with(parts);
    let engine = &setup.engine;
    nearfold_corpus::generate(&setup.files, 3000, 1).unwrap();
    setup.add();
    set(engine, "scan.schedule", "hours:1");
    later(engine, &time, HOUR + 1);
    time.fetch_add(200, Ordering::SeqCst);
    set(engine, "appearance.theme", "light");
    let job = until("the scan", || jobs(engine).first().cloned());
    engine.with(|index| index.cancel_scan(job.id)).unwrap();
    let ended = wait(engine, job.id);
    later(engine, &time, 200);
    until("ended", || (!status(engine).running).then_some(()));
    later(engine, &time, 200);
    assert_eq!(jobs(engine).len(), 1, "{ended:?}");
}

struct Opens;

impl Launcher for Opens {
    fn open(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
    fn reveal(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn recent_files_show_what_changed_and_opened_ones_only_when_asked_for() {
    let setup = Setup::new();
    let engine = &setup.engine;
    setup.write("Work/plan.txt", "plan");
    for number in 0..8 {
        setup.write(&format!("Many/{number}.txt"), "x");
    }
    setup.write("node_modules/hidden.txt", "x");
    let root = setup.add();
    setup.scan(&root);
    let recent = || engine.with(|index| index.recent_files()).unwrap();
    let list = recent();
    let shown: usize = list.groups.iter().map(|group| group.files.len()).sum();
    let more: u32 = list
        .groups
        .iter()
        .flat_map(|group| &group.more)
        .map(|more| more.files)
        .sum();
    assert_eq!((shown, more), (6, 3), "five of the many, and the plan");
    assert!(!list.cut && !list.remembers_opened);

    let plan = setup.find("plan")[0].id;
    let opened = || {
        recent()
            .groups
            .iter()
            .flat_map(|group| &group.files)
            .any(|file| file.kind == RecentKind::Opened)
    };
    engine.open_file(plan, &Opens).unwrap();
    assert!(!opened(), "off unless the person wants it");
    set(engine, "privacy.rememberOpened", "on");
    engine.open_file(plan, &Opens).unwrap();
    engine.open_file(plan, &Opens).unwrap();
    assert!(opened());
    assert_eq!(recent().often[0].file.id, plan);
    set(engine, "privacy.rememberOpened", "off");
    set(engine, "privacy.rememberOpened", "on");
    assert!(!opened(), "switching it off forgets");

    // A skip rule hides a file at once, before the next scan.
    engine
        .with(|index| index.add_exclusion(None, ExclusionKind::DirName, "Many"))
        .unwrap();
    let files = recent()
        .groups
        .iter()
        .map(|group| group.files.len())
        .sum::<usize>();
    assert_eq!(files, 1);
}

#[test]
fn former_places_are_found_and_forgotten() {
    let setup = Setup::new();
    let engine = &setup.engine;
    let old = setup.write("Old/letter.txt", "dear");
    setup.write("Old/secret.txt", "private");
    let root = setup.add();
    setup.scan(&root);
    fs::create_dir(setup.files.join("New")).unwrap();
    fs::rename(&old, setup.files.join("New/letter.txt")).unwrap();
    fs::remove_file(setup.files.join("Old/secret.txt")).unwrap();
    setup.scan(&root);
    let ask = |text: &str| engine.with(|index| index.where_is(text)).unwrap();
    let letter = ask("letter");
    assert_eq!(letter[0].now, WhereNow::Moved);
    assert!(letter[0].display_folder.ends_with("Old"));
    assert!(letter[0].files[0].file.display_folder.ends_with("New"));
    assert_eq!(ask("secret")[0].now, WhereNow::NotListed);
    assert!(engine.with(|index| index.where_is(" ")).is_err());

    engine
        .with(|index| index.add_exclusion(None, ExclusionKind::DirName, "Old"))
        .unwrap();
    assert!(ask("secret").is_empty(), "a skip rule leaves no names");
    fs::remove_file(setup.files.join("New/letter.txt")).unwrap();
    setup.scan(&root);
    assert_eq!(ask("letter").len(), 1);
    set(engine, "privacy.rememberMoved", "off");
    assert!(ask("letter").is_empty());
}
