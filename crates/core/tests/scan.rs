mod common;

use common::*;
use nearfold_core::{ErrorCode, JobState, RootStatus};
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn the_index_matches_the_disk() {
    let setup = Setup::with_corpus(1000);
    let root = setup.add();
    let job = setup.scan(&root);

    assert_eq!(job.state, JobState::Completed);
    assert_eq!(job.files_seen, 1000);
    let (indexed, disk) = (indexed(&setup.engine), on_disk(&setup.files));
    assert_eq!(indexed.len(), 1000);
    assert_eq!(indexed, disk);
    assert_eq!(
        job.bytes_seen,
        disk.values().map(|(size, _)| size).sum::<i64>()
    );

    // The corpus holds one link that points back to its own folder.
    let reasons = setup.reasons(&job);
    assert_eq!(
        reasons,
        [("link_skipped".into(), "awkward/links/loop".into())]
    );
    let root = &setup.engine.with(|index| index.list_roots()).unwrap()[0];
    assert_eq!((root.status, root.files), (RootStatus::Ready, 1000));
    assert!(root.last_scan_ms.is_some());
}

#[test]
fn originals_are_unchanged_by_scan_rescan_cancel_and_reset() {
    let setup = Setup::with_corpus(600);
    let before = snapshot(&setup.files);
    let root = setup.add();
    setup.scan(&root);
    setup.scan(&root);
    let job = setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup
        .engine
        .with(|index| index.cancel_scan(job.id))
        .unwrap();
    wait(&setup.engine, job.id);
    setup
        .engine
        .with(|index| index.remove_root(root.id))
        .unwrap();
    setup.engine.reset_index(true).unwrap();
    assert!(snapshot(&setup.files) == before);
}

#[cfg(windows)]
#[test]
fn files_are_never_opened() {
    use std::os::windows::fs::OpenOptionsExt;
    let setup = Setup::new();
    let path = setup.write("locked.txt", "secret");
    // While this is held, any attempt to open the file fails.
    let _locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(fs::File::open(&path).is_err());

    let job = setup.scan(&setup.add());
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
    assert_eq!(setup.find("locked")[0].size, 6);
}

#[test]
fn links_never_lead_outside_the_chosen_folder() {
    let setup = Setup::new();
    let outside = setup.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("private.txt"), "x").unwrap();
    setup.write("inside.txt", "x");
    link_folder(&setup.files.join("door"), &outside);

    let job = setup.scan(&setup.add());
    assert_eq!(setup.names(""), ["inside.txt"]);
    assert_eq!(
        setup.reasons(&job),
        [("link_skipped".into(), "door".into())]
    );
}

#[test]
fn a_folder_swapped_for_a_link_is_not_followed() {
    let setup = Setup::new();
    setup.write("mine.txt", "x");
    let root = setup.add();
    setup.scan(&root);

    let elsewhere = setup.temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("private.txt"), "x").unwrap();
    fs::rename(&setup.files, setup.temp.path().join("moved away")).unwrap();
    link_folder(&setup.files, &elsewhere);

    let job = setup.scan(&root);
    assert_eq!(job.state, JobState::Failed);
    assert_eq!(setup.reasons(&job)[0].0, "root_replaced");
    assert_eq!(setup.names(""), ["mine.txt"]);
}

#[test]
fn pause_stops_progress_and_resume_finishes_the_job() {
    let setup = Setup::with_corpus(3000);
    let root = setup.add();
    let job = setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    // Folders already being listed may still arrive, later on a busy PC.
    let status = || setup.engine.with(|index| index.list_roots()).unwrap()[0].status;
    let asked = Instant::now();
    while status() != RootStatus::Paused && asked.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(status(), RootStatus::Paused);
    std::thread::sleep(Duration::from_millis(300));
    let paused = setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    assert_eq!(paused.state, JobState::Paused);
    assert!(paused.files_seen < 3000);

    std::thread::sleep(Duration::from_millis(200));
    let later = setup.engine.with(|index| index.scan_job(job.id)).unwrap();
    assert_eq!(later.files_seen, paused.files_seen);

    setup
        .engine
        .with(|index| index.resume_scan(job.id))
        .unwrap();
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn a_cancelled_rescan_loses_nothing_and_can_be_repeated() {
    let setup = Setup::with_corpus(2000);
    let root = setup.add();
    setup.scan(&root);
    let before = indexed(&setup.engine);

    let job = setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    // Also proves that a paused scan can be cancelled.
    setup
        .engine
        .with(|index| index.cancel_scan(job.id))
        .unwrap();
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Cancelled);
    assert_eq!(indexed(&setup.engine), before);
    // Asking again after the end is harmless.
    let again = setup
        .engine
        .with(|index| index.cancel_scan(job.id))
        .unwrap();
    assert_eq!(again.state, JobState::Cancelled);

    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), before);
}

#[test]
fn a_paused_scan_is_still_paused_after_a_restart() {
    let mut setup = Setup::with_corpus(3000);
    let root = setup.add();
    let job = setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup.engine.with(|index| index.pause_scan(job.id)).unwrap();
    std::thread::sleep(Duration::from_millis(100));

    // Closing the app stops the threads. The old engine must go before a new one may open.
    let spare = tempfile::tempdir().unwrap();
    drop(std::mem::replace(&mut setup.engine, open(spare.path())));
    setup.engine = open(setup.temp.path());

    std::thread::sleep(Duration::from_millis(200));
    let paused = setup.engine.with(|index| index.scan_job(job.id)).unwrap();
    assert_eq!(paused.state, JobState::Paused);
    assert!(indexed(&setup.engine).len() < 3000);
    setup
        .engine
        .with(|index| index.resume_scan(job.id))
        .unwrap();
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn a_folder_is_scanned_once_at_a_time_and_unknown_ids_are_refused() {
    let setup = Setup::with_corpus(1000);
    let root = setup.add();
    let code = |result: nearfold_core::Result<_>| result.map(|_: ()| ()).unwrap_err().code;
    setup
        .engine
        .with(|index| {
            assert_eq!(code(index.start_scan(999).map(drop)), ErrorCode::NotFound);
            assert_eq!(code(index.pause_scan(999).map(drop)), ErrorCode::NotFound);
            assert_eq!(code(index.remove_root(999)), ErrorCode::NotFound);
            let job = index.start_scan(root.id)?;
            index.pause_scan(job.id)?;
            assert_eq!(index.start_scan(root.id)?.id, job.id);
            assert_eq!(code(index.remove_root(root.id)), ErrorCode::AlreadyRunning);
            index.cancel_scan(job.id)
        })
        .unwrap();
}

#[test]
fn searching_and_changing_settings_work_during_a_scan() {
    let setup = Setup::with_corpus(3000);
    let other = setup.temp.path().join("other");
    fs::create_dir(&other).unwrap();
    let root = setup.add();
    let job = setup
        .engine
        .with(|index| index.start_scan(root.id))
        .unwrap();
    setup.engine.with(|index| index.add_root(&other)).unwrap();
    let mut searches = 0;
    while setup
        .engine
        .with(|index| index.scan_job(job.id))
        .unwrap()
        .state
        == JobState::Running
    {
        setup.find("budget");
        searches += 1;
    }
    assert!(searches > 0);
    assert_eq!(wait(&setup.engine, job.id).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine).len(), 3000);
}
