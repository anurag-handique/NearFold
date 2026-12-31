//! Moving files on a drive that is full, and between two drives. `node scripts/drives.mjs` attaches small drives
//! and runs these.

mod common;

use common::*;
use nearfold_core::{ChangeState, Engine, ErrorCode, JobState, Plan, ScanJob, SortBy};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn prepared(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).expect("run it with node scripts/drives.mjs"))
}

/// Takes all the space of a drive, until it is dropped.
struct Full(PathBuf);

impl Full {
    fn fill(drive: &Path) -> Self {
        let full = Self(drive.join("filler"));
        fs::create_dir(&full.0).unwrap();
        // Many small files as well: NTFS keeps those, and new folders, in a list that has space of its own.
        for size in [1 << 20, 1 << 12, 1 << 9, 1] {
            let mut failures = 0;
            for number in 0.. {
                let written = File::create(full.0.join(format!("{size} {number}")))
                    .and_then(|mut file| file.write_all(&vec![1; size]));
                match written {
                    Ok(()) => failures = 0,
                    Err(error) => {
                        assert_eq!(error.kind(), ErrorKind::StorageFull, "{error}");
                        failures += 1;
                    }
                }
                if failures == 3 {
                    break;
                }
            }
        }
        full
    }

    /// Gives back about this much.
    fn give_back(&self, kilobytes: u64) {
        let mut left = kilobytes * 1024;
        for size in [1 << 20, 1 << 12] {
            for entry in fs::read_dir(&self.0).unwrap() {
                let entry = entry.unwrap();
                if left >= size && entry.metadata().unwrap().len() == size {
                    fs::remove_file(entry.path()).unwrap();
                    left -= size;
                }
            }
        }
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn plan(engine: &Engine) -> Plan {
    engine.plan_moves(top(engine), SortBy::Type).unwrap()
}

/// The approved folder itself.
fn top(engine: &Engine) -> i64 {
    let folders = engine.loose_folders().unwrap();
    let top = folders
        .iter()
        .min_by_key(|folder| folder.display_path.len());
    top.unwrap().id
}

fn all(plan: &Plan) -> Vec<i64> {
    plan.items.iter().map(|item| item.number).collect()
}

fn run(engine: &Engine, plan: &Plan) -> ScanJob {
    let job = engine.approve_moves(plan.id, &all(plan)).unwrap();
    wait(engine, job.id)
}

fn wait_for_all(engine: &Engine) {
    let started = Instant::now();
    loop {
        let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
        let busy = |state| matches!(state, JobState::Queued | JobState::Running);
        if !jobs.items.iter().any(|job| busy(job.state)) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{jobs:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// How many files stayed, for each reason.
fn reasons(engine: &Engine, change: i64) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for item in engine.list_change_items(change, None).unwrap().items {
        if let Some(reason) = item.reason {
            *found.entry(reason).or_default() += 1;
        }
    }
    found
}

fn contents(folder: &Path) -> Vec<Vec<u8>> {
    let mut all: Vec<_> = snapshot(folder)
        .into_values()
        .map(|(bytes, _)| bytes)
        .collect();
    all.sort();
    all
}

/// Files still in the folder itself. Works while others are being moved out of it.
fn not_moved(files: &Path) -> usize {
    let entries = fs::read_dir(files).unwrap();
    entries
        .filter(|entry| entry.as_ref().unwrap().path().extension().is_some())
        .count()
}

/// Moves whatever is still in its new place back.
fn undo_all(engine: &Engine) {
    for change in engine.list_changes(None).unwrap().items {
        assert_eq!(change.state, ChangeState::Ended);
        if change.moved > 0 {
            let job = engine.undo_change(change.id).unwrap();
            let job = wait(engine, job.id);
            assert_eq!((job.state, job.errors), (JobState::Completed, 0));
        }
    }
}

#[test]
#[ignore = "needs a small drive: node scripts/drives.mjs"]
fn drive_full_of_files_keeps_every_file() {
    let drive = prepared("NEARFOLD_DRIVE");
    let own = tempfile::tempdir().unwrap();
    let files = drive.join("organised");
    // One folder is there already; the others have to be made, which needs space.
    fs::create_dir_all(files.join("Documents")).unwrap();
    for number in 0..60 {
        let kind = ["pdf", "jpg", "mp3"][number % 3];
        let name = format!("a file with a longer name, number {number}.{kind}");
        fs::write(files.join(name), format!("contents {number}")).unwrap();
    }
    let engine = open(own.path());
    let root = engine.with(|index| index.add_root(&files)).unwrap();
    let scan = engine.with(|index| index.start_scan(root.id)).unwrap();
    assert_eq!(wait(&engine, scan.id).state, JobState::Completed);
    let before = snapshot(&files);
    let expected = contents(&files);

    let full = Full::fill(&drive);
    let shown = plan(&engine);
    let job = run(&engine, &shown);
    let change = engine.list_changes(None).unwrap().items[0].clone();
    let why = reasons(&engine, change.id);
    println!("full drive: {} moved, stayed: {why:?}", change.moved);
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(contents(&files), expected);
    assert_eq!(change.moved + change.kept, 60);
    assert!(why.get("disk_full").is_some_and(|count| *count > 0));
    assert_eq!(why.len(), 1, "{why:?}");
    // Moving back works, or says why not, on a drive that is still full.
    if change.moved > 0 {
        let job = engine.undo_change(change.id).unwrap();
        let job = wait(&engine, job.id);
        println!("undone while full: {}, not: {}", job.files_seen, job.errors);
        assert_eq!(contents(&files), expected);
    }
    wait_for_all(&engine);
    assert_eq!(indexed(&engine), on_disk(&files));

    // With space again, everything that stayed can move, and all of it can come back.
    drop(full);
    undo_all(&engine);
    assert_eq!(snapshot(&files), before);
    wait_for_all(&engine);
    let shown = plan(&engine);
    let job = run(&engine, &shown);
    assert_eq!((job.files_seen, job.errors), (60, 0));
    undo_all(&engine);
    assert_eq!(snapshot(&files), before);
    wait_for_all(&engine);
    drop(engine);
    fs::remove_dir_all(&files).unwrap();
}

/// The list of moves and the index are on the full drive, the files on another one. Each move has to be on the
/// disk in that list first, so without space nothing more may move.
#[test]
#[ignore = "needs a small drive: node scripts/drives.mjs"]
fn drive_full_of_the_index_moves_nothing_unrecorded() {
    let drive = prepared("NEARFOLD_DRIVE");
    let (mut refused, mut partial, mut complete) = (0, 0, 0);
    for kilobytes in [0, 8, 32, 64, 96, 128, 192, 1024, 2048, 4096, 16384] {
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("files");
        fs::create_dir(&files).unwrap();
        for number in 0..60 {
            let kind = ["pdf", "jpg", "mp3"][number % 3];
            let name = format!("a file with a longer name, number {number}.{kind}");
            fs::write(files.join(name), format!("contents {number}")).unwrap();
        }
        let own = drive.join("own");
        let engine = open(&own);
        let root = engine.with(|index| index.add_root(&files)).unwrap();
        let scan = engine.with(|index| index.start_scan(root.id)).unwrap();
        wait(&engine, scan.id);
        let before = snapshot(&files);
        let shown = plan(&engine);

        let full = Full::fill(&drive);
        full.give_back(kilobytes);
        let ended = match engine.approve_moves(shown.id, &all(&shown)) {
            Ok(job) => {
                // The end of the job may not be recorded either. Then it is over when nothing moves for a while.
                let mut last = (not_moved(&files), Instant::now());
                loop {
                    std::thread::sleep(Duration::from_millis(50));
                    let state = engine
                        .with(|index| index.scan_job(job.id))
                        .map(|job| job.state);
                    let now = not_moved(&files);
                    if now != last.0 {
                        last = (now, Instant::now());
                    }
                    let busy = matches!(state, Ok(JobState::Queued | JobState::Running) | Err(_));
                    if !busy || last.1.elapsed() > Duration::from_secs(5) {
                        break format!("{state:?}");
                    }
                }
            }
            Err(error) => {
                assert_eq!(error.code, ErrorCode::Unavailable, "{error}");
                assert_eq!(snapshot(&files), before);
                format!("refused: {error}")
            }
        };
        // Waits for a job that still runs.
        drop(engine);
        let moved = 60 - not_moved(&files);
        println!("{kilobytes} KB free: {moved} moved, {ended}");
        match moved {
            0 => refused += 1,
            60 => complete += 1,
            _ => partial += 1,
        }
        assert_eq!(contents(&files).len(), 60);

        // As after closing the app, making space, and starting it again.
        drop(full);
        let engine = open(&own);
        let known: i64 = engine
            .list_changes(None)
            .unwrap()
            .items
            .iter()
            .map(|change| change.moved)
            .sum();
        assert_eq!(known, moved as i64, "a move is not in the list");
        undo_all(&engine);
        assert_eq!(snapshot(&files), before);
        wait_for_all(&engine);
        assert_eq!(indexed(&engine), on_disk(&files));
        drop(engine);
        fs::remove_dir_all(&own).unwrap();
    }
    println!("nothing moved {refused} times, a part {partial} times, everything {complete} times");
    assert!(refused > 0 && complete > 0);
}

/// The folder `Documents` is another drive. A move there would have to copy, so it is refused.
#[test]
#[ignore = "needs a second drive: node scripts/drives.mjs"]
fn drive_inside_the_folder_gets_no_files() {
    let files = prepared("NEARFOLD_TWO_DRIVES");
    let second = files.join("Documents");
    let own = tempfile::tempdir().unwrap();
    for name in ["report.pdf", "notes.txt", "photo.jpg", "song.mp3"] {
        fs::write(files.join(name), format!("contents of {name}")).unwrap();
    }
    fs::write(second.join("already here.txt"), "on the other drive").unwrap();
    let before = snapshot(&files);
    let engine = open(own.path());
    let root = engine.with(|index| index.add_root(&files)).unwrap();
    let scan = engine.with(|index| index.start_scan(root.id)).unwrap();
    wait(&engine, scan.id);
    let planned = engine.plan_moves(top(&engine), SortBy::Type);
    if cfg!(windows) {
        // A drive inside a folder is a link here, and those are never followed.
        let error = planned.unwrap_err();
        println!("two drives: no plan: {error}");
        assert_eq!(error.code, ErrorCode::NotAllowed);
    } else {
        let shown = planned.unwrap();
        let job = run(&engine, &shown);
        let change = engine.list_changes(None).unwrap().items[0].clone();
        let why = reasons(&engine, change.id);
        println!("two drives: {} moved, stayed: {why:?}", change.moved);
        assert_eq!((job.state, job.errors), (JobState::Completed, 2));
        assert_eq!((change.moved, why["other_drive"]), (2, 2));
        for name in ["report.pdf", "notes.txt"] {
            assert!(files.join(name).exists() && !second.join(name).exists());
        }
        undo_all(&engine);
    }
    assert_eq!(snapshot(&files), before);
    wait_for_all(&engine);
    drop(engine);
    fs::remove_file(second.join("already here.txt")).unwrap();
}
