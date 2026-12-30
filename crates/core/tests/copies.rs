mod common;

use common::*;
use nearfold_core::{
    CopyRow, DuplicateGroup, DuplicateSummary, ErrorCode, JobKind, JobState, ScanJob,
};
use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, SystemTime};

const LARGE: usize = 300 * 1024;

fn compare(setup: &Setup) -> ScanJob {
    let job = setup.engine.with(|index| index.find_duplicates()).unwrap();
    assert_eq!(job.kind, JobKind::Copies);
    wait(&setup.engine, job.id)
}

fn summary(setup: &Setup) -> DuplicateSummary {
    setup
        .engine
        .with(|index| index.duplicate_summary())
        .unwrap()
}

fn groups(setup: &Setup) -> Vec<DuplicateGroup> {
    let (mut all, mut cursor) = (Vec::new(), None);
    loop {
        let page = setup
            .engine
            .with(|index| index.list_duplicate_groups(cursor.as_deref()))
            .unwrap();
        all.extend(page.items);
        cursor = page.next_cursor;
        if cursor.is_none() {
            return all;
        }
    }
}

fn copies(setup: &Setup, file: i64) -> Vec<CopyRow> {
    setup
        .engine
        .with(|index| index.list_copies(file, None))
        .unwrap()
        .items
}

fn bytes(setup: &Setup, name: &str, content: &[u8]) {
    let path = setup.write(name, "");
    fs::write(path, content).unwrap();
}

#[test]
fn copies_are_found_by_contents_and_nothing_else() {
    let setup = Setup::new();
    let mut large = vec![7_u8; LARGE];
    bytes(&setup, "large one.bin", &large);
    bytes(&setup, "deep/large two.dat", &large);
    bytes(&setup, "deep/large three.bin", &large);
    // The same size and the same ends, but different in the middle.
    large[LARGE / 2] = 8;
    bytes(&setup, "almost.bin", &large);
    setup.write("a.txt", "same words");
    setup.write("b.txt", "same words");
    setup.write("c.txt", "other word");
    setup.write("empty 1.txt", "");
    setup.write("empty 2.txt", "");
    let root = setup.add();
    setup.scan(&root);
    assert_eq!(summary(&setup).checked_ms, None);
    assert!(summary(&setup).outdated);
    let before = snapshot(&setup.files);

    let job = compare(&setup);
    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
    let found = groups(&setup);
    let sizes: Vec<_> = found
        .iter()
        .map(|group| (group.size, group.copies, group.extra_bytes))
        .collect();
    assert_eq!(sizes, [(LARGE as i64, 3, 2 * LARGE as i64), (10, 2, 10)]);
    let mut names: Vec<_> = copies(&setup, found[0].file_id)
        .into_iter()
        .map(|copy| copy.name)
        .collect();
    names.sort();
    assert_eq!(names, ["large one.bin", "large three.bin", "large two.dat"]);
    let summary = summary(&setup);
    assert_eq!((summary.groups, summary.outdated), (2, false));
    assert_eq!(summary.extra_bytes, 2 * LARGE as i64 + 10);
    let details = |name: &str| {
        let id = setup.find(name)[0].id;
        setup
            .engine
            .with(|index| index.get_file(id))
            .unwrap()
            .copies
    };
    assert_eq!(
        (details("a.txt"), details("c.txt"), details("almost")),
        (1, 0, 0)
    );
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn the_generated_folder_gives_exactly_the_real_copies() {
    let setup = Setup::with_corpus(3000);
    let root = setup.add();
    setup.scan(&root);
    compare(&setup);
    // Every group is real, and every real group is there.
    let groups = groups(&setup);
    for group in &groups {
        let rows = copies(&setup, group.file_id);
        let read = |row: &CopyRow| {
            fs::read(std::path::Path::new(&row.display_folder).join(&row.name)).unwrap()
        };
        let first = read(&rows[0]);
        assert_eq!(first.len() as i64, group.size);
        assert!(rows.iter().all(|row| read(row) == first));
    }
    let mut all: BTreeMap<Vec<u8>, i64> = BTreeMap::new();
    for ((folder, name), _) in indexed(&setup.engine) {
        let content = fs::read(std::path::Path::new(&folder).join(name)).unwrap();
        if !content.is_empty() {
            *all.entry(content).or_default() += 1;
        }
    }
    let mut real: Vec<(i64, i64)> = all
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(content, count)| (content.len() as i64, count))
        .collect();
    let mut found: Vec<(i64, i64)> = groups
        .iter()
        .map(|group| (group.size, group.copies))
        .collect();
    real.sort();
    found.sort();
    assert!(!real.is_empty());
    assert_eq!(found, real);
}

#[test]
fn two_names_of_one_file_are_not_copies() {
    let setup = Setup::new();
    let one = setup.write("one.txt", "the same file");
    fs::hard_link(&one, setup.files.join("two.txt")).unwrap();
    let root = setup.add();
    setup.scan(&root);
    compare(&setup);
    assert!(groups(&setup).is_empty());
    assert!(!summary(&setup).outdated);

    setup.write("real copy.txt", "the same file");
    setup.scan(&root);
    assert!(summary(&setup).outdated);
    compare(&setup);
    let found = groups(&setup);
    assert_eq!(
        (found.len(), found[0].copies, found[0].extra_bytes),
        (1, 2, 13)
    );
    let rows = copies(&setup, found[0].file_id);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.iter().filter(|row| row.same_file).count(), 1);
}

#[test]
fn a_file_that_changed_since_the_scan_is_not_called_a_copy() {
    let setup = Setup::new();
    for name in ["a.txt", "b.txt", "c.txt"] {
        setup.write(name, "same words");
    }
    let root = setup.add();
    setup.scan(&root);
    setup.write("b.txt", "diff words");
    let later = SystemTime::now() + Duration::from_secs(60);
    let file = fs::File::options()
        .write(true)
        .open(setup.files.join("b.txt"))
        .unwrap();
    file.set_modified(later).unwrap();
    drop(file);
    fs::remove_file(setup.files.join("c.txt")).unwrap();
    let job = compare(&setup);
    assert_eq!(job.state, JobState::Completed);
    let mut reasons: Vec<_> = setup
        .reasons(&job)
        .into_iter()
        .map(|(reason, _)| reason)
        .collect();
    reasons.sort();
    assert_eq!(reasons, ["changed", "not_found"]);
    assert!(groups(&setup).is_empty());

    // Hashes from before a change are not used again.
    setup.write("c.txt", "same words");
    setup.scan(&root);
    compare(&setup);
    assert_eq!(groups(&setup)[0].copies, 2);
    setup.write("a.txt", "SAME words");
    let file = fs::File::options()
        .write(true)
        .open(setup.files.join("a.txt"))
        .unwrap();
    file.set_modified(later).unwrap();
    drop(file);
    compare(&setup);
    assert!(
        groups(&setup).is_empty(),
        "the disk, not the index, decides"
    );
}

#[test]
fn a_second_check_reads_nothing_again() {
    let setup = Setup::new();
    for name in ["a.bin", "b.bin"] {
        bytes(&setup, name, &vec![1; LARGE]);
    }
    let root = setup.add();
    setup.scan(&root);
    assert_eq!(compare(&setup).bytes_seen, 2 * (LARGE as i64 + 128 * 1024));
    assert_eq!(compare(&setup).bytes_seen, 0);
    setup.scan(&root);
    let again = compare(&setup);
    assert_eq!((again.bytes_seen, again.files_seen), (0, 2));
    assert_eq!(groups(&setup).len(), 1);
}

#[test]
fn it_pauses_cancels_and_goes_on_after_a_restart() {
    let setup = Setup::new();
    for number in 0..12_u8 {
        let mut content = vec![number / 2; 24 * 1024 * 1024];
        content[0] = 1;
        content[24 * 1024 * 1024 - 1] = 1;
        bytes(&setup, &format!("{number}.bin"), &content);
    }
    let root = setup.add();
    setup.scan(&root);
    let index = |action: &dyn Fn(&nearfold_core::Index) -> nearfold_core::Result<ScanJob>| {
        setup.engine.with(action).unwrap()
    };
    let job = index(&|index| index.find_duplicates());
    assert_eq!(
        index(&|index| index.pause_scan(job.id)).state,
        JobState::Paused
    );
    std::thread::sleep(Duration::from_millis(100));
    let paused = index(&|index| index.scan_job(job.id));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        index(&|index| index.scan_job(job.id)).bytes_seen,
        paused.bytes_seen
    );
    // One job at a time, and no folder goes away under it.
    let refused = [
        setup
            .engine
            .with(|index| index.start_scan(root.id))
            .unwrap_err(),
        setup
            .engine
            .with(|index| index.find_duplicates())
            .unwrap_err(),
        setup
            .engine
            .with(|index| index.remove_root(root.id))
            .unwrap_err(),
    ];
    assert!(
        refused
            .iter()
            .all(|error| error.code == ErrorCode::AlreadyRunning)
    );
    index(&|index| index.resume_scan(job.id));
    std::thread::sleep(Duration::from_millis(60));
    index(&|index| index.cancel_scan(job.id));
    let cancelled = wait(&setup.engine, job.id);
    assert_eq!(cancelled.state, JobState::Cancelled);

    let job = index(&|index| index.find_duplicates());
    std::thread::sleep(Duration::from_millis(60));
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    let engine = open(temp.path());
    assert_eq!(
        engine.with(|index| index.scan_job(job.id)).unwrap().state,
        JobState::Interrupted
    );
    let setup = Setup {
        engine,
        temp,
        files,
    };
    assert_eq!(compare(&setup).state, JobState::Completed);
    let found = groups(&setup);
    assert_eq!(found.len(), 6);
    assert!(found.iter().all(|group| group.copies == 2));
}

#[test]
fn links_and_missing_drives_are_left_out() {
    let setup = Setup::new();
    setup.write("a.txt", "same words");
    setup.write("folder/b.txt", "same words");
    let root = setup.add();
    setup.scan(&root);
    // The folder becomes a link to a place that was never approved.
    let outside = setup.temp.path().join("outside");
    fs::rename(setup.files.join("folder"), &outside).unwrap();
    link_folder(&setup.files.join("folder"), &outside);
    let job = compare(&setup);
    assert_eq!(setup.reasons(&job)[0].0, "changed");
    assert!(groups(&setup).is_empty());

    fs::rename(&setup.files, setup.temp.path().join("away")).unwrap();
    let job = compare(&setup);
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(setup.reasons(&job)[0].0, "root_unavailable");
    assert_eq!(summary(&setup).not_connected, 1);
}

#[cfg(windows)]
#[test]
fn a_locked_file_is_skipped_and_the_rest_goes_on() {
    use std::os::windows::fs::OpenOptionsExt;
    let setup = Setup::new();
    for name in ["a.txt", "b.txt", "locked.txt"] {
        setup.write(name, "same words");
    }
    let root = setup.add();
    setup.scan(&root);
    let locked = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(setup.files.join("locked.txt"))
        .unwrap();
    let job = compare(&setup);
    drop(locked);
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(setup.reasons(&job)[0].0, "in_use");
    assert_eq!(groups(&setup)[0].copies, 2);
}

#[test]
fn a_new_scan_after_finding_copies_still_sees_moves() {
    let setup = Setup::new();
    setup.write("a.txt", "same words");
    setup.write("b.txt", "same words");
    let root = setup.add();
    setup.scan(&root);
    compare(&setup);
    let id = setup.find("a.txt")[0].id;
    fs::rename(setup.files.join("a.txt"), setup.files.join("moved.txt")).unwrap();
    setup.scan(&root);
    assert_eq!(setup.find("moved.txt")[0].id, id);
    assert_eq!(groups(&setup)[0].copies, 2);
    assert!(!summary(&setup).outdated);
}

#[test]
fn the_type_comes_from_the_contents_when_the_name_is_wrong() {
    let setup = Setup::new();
    bytes(&setup, "letter.txt", b"%PDF-1.7\n1 0 obj");
    bytes(&setup, "right.pdf", b"%PDF-1.7\n1 0 obj");
    bytes(&setup, "words.txt", b"only words");
    let root = setup.add();
    setup.scan(&root);
    let kind = |name: &str| {
        setup
            .engine
            .unexpected_type(setup.find(name)[0].id)
            .unwrap()
    };
    assert_eq!(kind("letter").as_deref(), Some("pdf"));
    assert_eq!(kind("letter").as_deref(), Some("pdf"));
    assert_eq!((kind("right"), kind("words")), (None, None));
    // A change makes the stored answer worthless.
    bytes(&setup, "letter.txt", b"now only words here");
    setup.scan(&root);
    assert_eq!(kind("letter"), None);
}

#[test]
fn storage_totals_agree_with_the_disk() {
    let setup = Setup::with_corpus(2000);
    let root = setup.add();
    setup.scan(&root);
    let disk = indexed(&setup.engine);
    assert_eq!(disk, on_disk(&setup.files));
    let storage = setup.engine.storage_summary().unwrap();
    let total: i64 = disk.values().map(|(size, _)| size).sum();
    assert_eq!((storage.files, storage.bytes), (disk.len() as i64, total));
    let sum = |parts: Vec<(i64, i64)>| {
        parts
            .into_iter()
            .fold((0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1))
    };
    let expected = (storage.files, total);
    assert_eq!(
        sum(storage
            .by_extension
            .iter()
            .map(|part| (part.files, part.bytes))
            .collect()),
        expected
    );
    assert_eq!(
        sum(storage
            .by_drive
            .iter()
            .map(|part| (part.files, part.bytes))
            .collect()),
        expected
    );
    assert_eq!(storage.by_drive.len(), 1);
    assert_eq!(storage.by_drive[0].capacity.is_some(), cfg!(windows));
    let base = display(&setup.files);
    for folder in storage.by_folder.iter().filter(|folder| !folder.loose) {
        let real: i64 = disk
            .iter()
            .filter(|((place, _), _)| std::path::Path::new(place).starts_with(&folder.display_path))
            .map(|(_, (size, _))| size)
            .sum();
        assert_eq!(folder.bytes, real, "{}", folder.display_path);
        assert!(folder.display_path.starts_with(&base));
    }
}
