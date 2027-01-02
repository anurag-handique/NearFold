//! The queue: order, cancelling, restarts and the performance modes.

mod common;

use common::*;
use neofile_core::{
    Engine, Hold, JobKind, JobState, Notice, Parts, Root, ScanJob, Surroundings, SystemFolders,
};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A first folder with many files, and three small ones.
fn folders() -> (Setup, Vec<Root>) {
    let setup = Setup::with_corpus(3000);
    let mut roots = vec![setup.add()];
    for name in ["b", "c", "d"] {
        let folder = setup.temp.path().join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(format!("in {name}.txt")), name).unwrap();
        roots.push(setup.engine.with(|index| index.add_root(&folder)).unwrap());
    }
    (setup, roots)
}

fn scan(engine: &Engine, root: &Root) -> ScanJob {
    engine.with(|index| index.start_scan(root.id)).unwrap()
}

fn state(engine: &Engine, job: &ScanJob) -> JobState {
    engine.with(|index| index.scan_job(job.id)).unwrap().state
}

fn all(engine: &Engine) -> Vec<ScanJob> {
    engine
        .with(|index| index.list_scan_jobs(None))
        .unwrap()
        .items
}

/// Closes the app in an orderly way and opens it again.
fn restart(setup: &mut Setup) {
    let spare = tempfile::tempdir().unwrap();
    drop(std::mem::replace(&mut setup.engine, open(spare.path())));
    setup.engine = open(setup.temp.path());
}

#[test]
fn jobs_run_one_at_a_time_in_the_order_they_were_asked_for() {
    let (setup, roots) = folders();
    let engine = &setup.engine;
    let first = scan(engine, &roots[0]);
    engine.with(|index| index.pause_scan(first.id)).unwrap();
    let copies = engine.with(|index| index.find_duplicates()).unwrap();
    let last = scan(engine, &roots[1]);
    assert_eq!(
        (copies.kind, copies.state),
        (JobKind::Copies, JobState::Queued)
    );
    assert_eq!(last.state, JobState::Queued);
    // Asking again does not add another one.
    assert_eq!(scan(engine, &roots[1]).id, last.id);
    assert_eq!(
        engine.with(|index| index.find_duplicates()).unwrap().id,
        copies.id
    );
    // A job that waits cannot be paused, and a paused one keeps its turn.
    std::thread::sleep(Duration::from_millis(100));
    engine.with(|index| index.pause_scan(last.id)).unwrap();
    assert_eq!(state(engine, &last), JobState::Queued);
    assert_eq!(state(engine, &copies), JobState::Queued);

    engine.with(|index| index.resume_scan(first.id)).unwrap();
    let started = Instant::now();
    loop {
        let jobs = all(engine);
        let running = jobs
            .iter()
            .filter(|job| job.state == JobState::Running)
            .count();
        assert!(running <= 1, "two jobs ran together");
        if jobs.iter().all(|job| job.state == JobState::Completed) {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120));
    }
    let ended = |job: &ScanJob| {
        engine
            .with(|index| index.scan_job(job.id))
            .unwrap()
            .finished_ms
            .unwrap()
    };
    assert!(ended(&first) <= ended(&copies) && ended(&copies) <= ended(&last));
}

#[test]
fn a_waiting_job_can_be_cancelled_and_goes_away_with_its_folder() {
    let (setup, roots) = folders();
    let engine = &setup.engine;
    let first = scan(engine, &roots[0]);
    engine.with(|index| index.pause_scan(first.id)).unwrap();
    let cancelled = scan(engine, &roots[1]);
    let removed = scan(engine, &roots[2]);
    let kept = scan(engine, &roots[3]);
    let now = engine
        .with(|index| index.cancel_scan(cancelled.id))
        .unwrap();
    assert_eq!(now.state, JobState::Cancelled);
    engine.with(|index| index.remove_root(roots[2].id)).unwrap();
    // Cancelling the one that runs lets the next one begin.
    engine.with(|index| index.cancel_scan(first.id)).unwrap();
    assert_eq!(wait(engine, kept.id).state, JobState::Completed);
    assert_eq!(state(engine, &first), JobState::Cancelled);
    assert_eq!(state(engine, &cancelled), JobState::Cancelled);
    assert!(all(engine).iter().all(|job| job.id != removed.id));
}

#[test]
fn removing_the_first_folder_keeps_a_waiting_check_for_copies() {
    let (setup, roots) = folders();
    let engine = &setup.engine;
    let first = scan(engine, &roots[1]);
    engine.with(|index| index.pause_scan(first.id)).unwrap();
    let copies = engine.with(|index| index.find_duplicates()).unwrap();
    if copies.state == JobState::Queued {
        engine.with(|index| index.remove_root(roots[0].id)).unwrap();
    }
    engine.with(|index| index.resume_scan(first.id)).unwrap();
    assert_eq!(wait(engine, copies.id).state, JobState::Completed);
}

#[test]
fn the_queue_survives_a_restart() {
    let (mut setup, roots) = folders();
    let running = scan(&setup.engine, &roots[0]);
    let waiting = scan(&setup.engine, &roots[1]);
    restart(&mut setup);
    assert_eq!(wait(&setup.engine, waiting.id).state, JobState::Completed);
    assert_eq!(state(&setup.engine, &running), JobState::Completed);
    assert_eq!(indexed(&setup.engine).len(), 3001);

    // A paused job stays paused and keeps its place before the others.
    let paused = scan(&setup.engine, &roots[0]);
    setup
        .engine
        .with(|index| index.pause_scan(paused.id))
        .unwrap();
    let waiting = scan(&setup.engine, &roots[1]);
    restart(&mut setup);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(state(&setup.engine, &paused), JobState::Paused);
    assert_eq!(state(&setup.engine, &waiting), JobState::Queued);
    setup
        .engine
        .with(|index| index.resume_scan(paused.id))
        .unwrap();
    assert_eq!(wait(&setup.engine, waiting.id).state, JobState::Completed);
}

#[test]
fn every_mode_finds_the_same_files_and_can_change_during_a_job() {
    let setup = Setup::with_corpus(3000);
    let root = setup.add();
    let engine = &setup.engine;
    let mode = |value: &str| {
        engine
            .with(|index| index.set_setting("performance.mode", value))
            .unwrap()
    };
    assert_eq!(mode("eco")["performance.mode"], "eco");
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    let expected = on_disk(&setup.files);
    assert_eq!(indexed(engine), expected);
    for value in ["performance", "balanced"] {
        mode(value);
        assert_eq!(setup.scan(&root).state, JobState::Completed);
        assert_eq!(indexed(engine), expected);
    }
    let job = engine.with(|index| index.find_duplicates()).unwrap();
    for value in ["eco", "performance", "eco", "balanced"] {
        mode(value);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(wait(engine, job.id).state, JobState::Completed);
    assert!(
        engine
            .with(|index| index.set_setting("performance.mode", "turbo"))
            .is_err()
    );
}

#[test]
fn a_rest_in_eco_ends_at_once_when_the_job_is_cancelled() {
    let setup = Setup::with_corpus(3000);
    let root = setup.add();
    let engine = &setup.engine;
    engine
        .with(|index| index.set_setting("performance.mode", "eco"))
        .unwrap();
    let job = scan(engine, &root);
    std::thread::sleep(Duration::from_millis(30));
    let asked = Instant::now();
    engine.with(|index| index.cancel_scan(job.id)).unwrap();
    wait(engine, job.id);
    assert!(asked.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_problem_is_told_once_for_the_whole_queue_without_names() {
    let temp = tempfile::tempdir().unwrap();
    let told: Arc<Mutex<Vec<Notice>>> = Arc::default();
    let into = Arc::clone(&told);
    let engine = Engine::open_with(
        &temp.path().join("data"),
        SystemFolders::default(),
        Parts {
            notify: Some(Arc::new(move |notice| into.lock().unwrap().push(notice))),
            ..Parts::default()
        },
    )
    .unwrap();
    let mut jobs = Vec::new();
    for name in ["Secret one", "Secret two", "Secret three"] {
        let folder = temp.path().join(name);
        fs::create_dir(&folder).unwrap();
        jobs.push(engine.with(|index| index.add_root(&folder)).unwrap());
    }
    for root in &jobs {
        wait(&engine, scan(&engine, root).id);
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(told.lock().unwrap().is_empty(), "quick scans are quiet");

    let first = engine.with(|index| index.start_scan(jobs[0].id)).unwrap();
    engine.with(|index| index.pause_scan(first.id)).unwrap();
    for name in ["Secret two", "Secret three"] {
        fs::remove_dir(temp.path().join(name)).unwrap();
    }
    let last = jobs[1..]
        .iter()
        .map(|root| scan(&engine, root).id)
        .last()
        .unwrap();
    engine.with(|index| index.resume_scan(first.id)).unwrap();
    assert_eq!(wait(&engine, last).state, JobState::Failed);
    std::thread::sleep(Duration::from_millis(200));
    let told = told.lock().unwrap();
    assert_eq!(told.last().unwrap().title, "2 jobs could not finish");
    assert!(
        told.iter()
            .all(|notice| !format!("{notice:?}").contains("Secret"))
    );
}

#[test]
fn closing_keeps_the_queue_and_refuses_everything_after_it() {
    let (mut setup, roots) = folders();
    let running = scan(&setup.engine, &roots[0]);
    setup.engine.close();
    assert!(setup.engine.with(|index| index.list_roots()).is_err());
    restart(&mut setup);
    assert_eq!(wait(&setup.engine, running.id).state, JobState::Completed);
}

/// Does `change` while another connection writes to the index, as a job does.
fn while_written<T: Send>(setup: &Setup, change: impl FnOnce(&Engine) -> T + Send) -> T {
    let index = rusqlite::Connection::open(setup.temp.path().join("data/index.db")).unwrap();
    index
        .execute_batch("BEGIN IMMEDIATE; UPDATE scan_roots SET status = 'ready';")
        .unwrap();
    std::thread::scope(|scope| {
        let change = scope.spawn(|| change(&setup.engine));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!change.is_finished(), "it did not wait");
        index.execute_batch("COMMIT").unwrap();
        change.join().unwrap()
    })
}

#[test]
fn settings_changed_while_the_index_is_written_wait_their_turn() {
    let setup = Setup::new();
    let settings = while_written(&setup, |engine| {
        engine.with(|index| index.set_setting("performance.mode", "eco"))
    });
    assert_eq!(settings.unwrap()["performance.mode"], "eco");

    let file = setup.temp.path().join("settings.json");
    fs::write(
        &file,
        r#"{"format":"neofile-settings","version":1,"settings":{"appearance.theme":"dark"}}"#,
    )
    .unwrap();
    let preview = setup.engine.read_import(&file).unwrap();
    let settings = while_written(&setup, |engine| engine.apply_import(preview.id, false));
    assert_eq!(settings.unwrap()["appearance.theme"], "dark");
}

/// An engine whose PC is what the test says, with the settings given.
fn beside(around: &Arc<Mutex<Surroundings>>, settings: &[(&str, &str)]) -> (Setup, Root) {
    let temp = tempfile::tempdir().unwrap();
    let files = temp.path().join("files");
    for folder in 0..200 {
        let folder = files.join(format!("folder {folder}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "a").unwrap();
    }
    let around = Arc::clone(around);
    let parts = Parts {
        look: Some(Arc::new(move || *around.lock().unwrap())),
        ..Parts::default()
    };
    let data = temp.path().join("data");
    let engine = Engine::open_with(&data, SystemFolders::default(), parts).unwrap();
    for (key, value) in settings {
        engine.with(|index| index.set_setting(key, value)).unwrap();
    }
    let root = engine.with(|index| index.add_root(&files)).unwrap();
    let setup = Setup {
        engine,
        temp,
        files,
    };
    (setup, root)
}

fn job(setup: &Setup, id: i64) -> ScanJob {
    setup.engine.with(|index| index.scan_job(id)).unwrap()
}

const NOON: Surroundings = Surroundings {
    on_battery: false,
    battery: None,
    full_screen: false,
    minute: 12 * 60,
};

#[test]
fn quiet_hours_hold_work_until_they_are_over_or_the_person_lets_it_through() {
    let around = Arc::new(Mutex::new(NOON));
    let (setup, root) = beside(&around, &[("performance.quietHours", "09:00-18:00")]);
    let held = scan(&setup.engine, &root).id;
    std::thread::sleep(Duration::from_millis(300));
    let now = job(&setup, held);
    assert_eq!(
        (now.state, now.held),
        (JobState::Paused, Some(Hold::QuietHours))
    );
    assert_eq!(now.files_seen, 0);
    // It can be cancelled at once, and the next one is held as well.
    setup.engine.with(|index| index.cancel_scan(held)).unwrap();
    assert_eq!(wait(&setup.engine, held).state, JobState::Cancelled);
    let next = scan(&setup.engine, &root).id;
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(job(&setup, next).held, Some(Hold::QuietHours));
    setup.engine.with(|index| index.resume_scan(next)).unwrap();
    assert_eq!(wait(&setup.engine, next).state, JobState::Completed);
    // Let through once, until the quiet hours are over.
    let more = scan(&setup.engine, &root).id;
    assert_eq!(wait(&setup.engine, more).state, JobState::Completed);
    around.lock().unwrap().minute = 18 * 60;
    std::thread::sleep(Duration::from_millis(1100));
    wait(&setup.engine, scan(&setup.engine, &root).id);
    around.lock().unwrap().minute = 9 * 60;
    std::thread::sleep(Duration::from_millis(1100));
    let next_day = scan(&setup.engine, &root).id;
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(job(&setup, next_day).held, Some(Hold::QuietHours));
    // It goes on by itself.
    around.lock().unwrap().minute = 18 * 60;
    assert_eq!(wait(&setup.engine, next_day).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn held_work_is_there_again_after_a_restart() {
    let around = Arc::new(Mutex::new(NOON));
    let (mut setup, root) = beside(&around, &[("performance.quietHours", "09:00-18:00")]);
    let held = scan(&setup.engine, &root).id;
    std::thread::sleep(Duration::from_millis(200));
    // Opened again without a way to look around, so nothing holds it.
    restart(&mut setup);
    assert_eq!(wait(&setup.engine, held).state, JobState::Completed);
}

#[cfg(windows)]
#[test]
fn a_full_screen_app_holds_work_unless_that_is_switched_off() {
    let full_screen = Surroundings {
        full_screen: true,
        ..NOON
    };
    let around = Arc::new(Mutex::new(full_screen));
    let (setup, root) = beside(&around, &[]);
    let held = scan(&setup.engine, &root).id;
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(job(&setup, held).held, Some(Hold::FullScreen));
    setup
        .engine
        .with(|index| index.set_setting("performance.pauseFullScreen", "off"))
        .unwrap();
    assert_eq!(wait(&setup.engine, held).state, JobState::Completed);
}

#[test]
fn only_real_times_are_quiet_hours() {
    let setup = Setup::new();
    let set = |value: &str| {
        let set = |index: &neofile_core::Index| index.set_setting("performance.quietHours", value);
        setup.engine.with(set).is_ok()
    };
    for good in ["off", "09:00-18:00", "22:30-06:15", "00:00-23:59"] {
        assert!(set(good), "{good}");
    }
    for bad in [
        "on",
        "",
        "9:00-18:00",
        "09:00-24:00",
        "09:60-10:00",
        "09:00-09:00",
        "+9:00-10:00",
        "09:00",
        "09:00-18:00-19:00",
        "09:00 - 18:00",
    ] {
        assert!(!set(bad), "{bad}");
    }
}

#[test]
fn several_folders_are_added_together_and_a_refused_one_stops_nothing() {
    let setup = Setup::new();
    let mut picked = Vec::new();
    for name in ["one", "two"] {
        let folder = setup.temp.path().join(name);
        fs::create_dir(&folder).unwrap();
        picked.push(folder);
    }
    // Inside a folder that is added just before it.
    let inside = picked[0].join("inside");
    fs::create_dir(&inside).unwrap();
    picked.insert(1, inside);
    picked.push(setup.temp.path().join("gone"));

    let result = setup.engine.with(|index| index.add_roots(&picked)).unwrap();
    assert_eq!(result.added.len(), 2);
    let names: Vec<_> = result.refused.iter().map(|each| &each.name).collect();
    assert_eq!(names, ["inside", "gone"]);
    assert!(result.refused[0].message.contains("already covered"));
    assert_eq!(
        setup.engine.with(|index| index.list_roots()).unwrap().len(),
        2
    );
}
