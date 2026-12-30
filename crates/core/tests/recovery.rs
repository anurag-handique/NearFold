//! Damaged indexes, and stops that give the program no chance to tidy up.

mod common;

use common::*;
use nearfold_core::{Engine, ErrorCode, ExclusionKind, JobState, SavedChoices, SystemFolders};
use rusqlite::Connection;
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Overwrites the pages that hold a table or index, leaving the rest of the file as it was.
fn damage(database: &Path, what: &str) {
    let connection = Connection::open(database).unwrap();
    connection
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let page: u32 = connection
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = ?1",
            [what],
            |row| row.get(0),
        )
        .unwrap();
    let size: u32 = connection
        .query_row("PRAGMA page_size", [], |row| row.get(0))
        .unwrap();
    drop(connection);
    let mut file = fs::File::options().write(true).open(database).unwrap();
    file.seek(SeekFrom::Start(u64::from(page - 1) * u64::from(size)))
        .unwrap();
    file.write_all(&vec![0x5a; size as usize]).unwrap();
}

#[test]
fn a_rebuilt_index_keeps_folders_rules_and_settings() {
    let setup = Setup::with_corpus(300);
    let root = setup.add();
    setup.scan(&root);
    let index = |setup: &Setup| {
        setup
            .engine
            .with(|index| Ok((index.list_exclusions()?, index.get_settings()?)))
            .unwrap()
    };
    setup
        .engine
        .with(|index| {
            index.add_exclusion(Some(root.id), ExclusionKind::DirName, "Private")?;
            let first = index.list_exclusions()?[0].id;
            index.remove_exclusion(first)?;
            index.set_setting("appearance.theme", "dark")
        })
        .unwrap();
    assert_eq!(
        setup.engine.rebuild_index(true).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    let choices = SavedChoices {
        text: "report".into(),
        root_id: Some(root.id),
        ..SavedChoices::default()
    };
    setup
        .engine
        .with(|index| index.save_search("Reports", &choices))
        .unwrap();
    let tagged = setup.find("")[0].clone();
    setup
        .engine
        .with(|index| index.set_file_groups(tagged.id, &[], &["Keep".into()]))
        .unwrap();
    let (rules, settings) = index(&setup);
    let files = snapshot(&setup.files);
    let Setup {
        engine,
        temp,
        files: folder,
    } = setup;
    drop(engine);
    damage(&temp.path().join("data/index.db"), "files");

    let engine = open(temp.path());
    let error = engine.with(|index| index.list_roots()).unwrap_err();
    assert_eq!(error.code, ErrorCode::IndexDamaged);
    assert_eq!(
        engine.rebuild_index(false).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    let result = engine.rebuild_index(true).unwrap();
    assert_eq!(result.folders, 1);
    assert!(result.folders_kept && result.rules_kept && result.settings_kept);
    assert!(result.library_kept);
    let setup = Setup {
        engine,
        temp,
        files: folder,
    };
    let (kept_rules, kept_settings) = index(&setup);
    let plain = |rules: &[nearfold_core::Exclusion]| -> Vec<_> {
        rules
            .iter()
            .map(|rule| (rule.root_id, rule.kind, rule.pattern.clone()))
            .collect()
    };
    assert_eq!(plain(&kept_rules), plain(&rules));
    assert_eq!(kept_settings, settings);
    let searches = setup.engine.with(|index| index.list_saved_searches());
    let searches = searches.unwrap();
    assert_eq!((searches.len(), &searches[0].search), (1, &choices));
    let roots = setup.engine.with(|index| index.list_roots()).unwrap();
    assert_eq!(
        (roots[0].id, &roots[0].display_path, roots[0].files),
        (root.id, &root.display_path, 0)
    );
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
    assert_eq!(snapshot(&setup.files), files);
    // The scan has found the tagged file again.
    let tag = setup.engine.with(|index| index.list_groups()).unwrap()[0].id;
    let page = setup.engine.with(|index| index.list_group_files(tag, None));
    let found = page.unwrap().items.remove(0).file;
    assert_eq!(
        (found.name, found.display_folder),
        (tagged.name, tagged.display_folder)
    );
}

#[test]
fn unreadable_rules_are_reported_and_the_defaults_return() {
    let setup = Setup::new();
    setup.add();
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    damage(&temp.path().join("data/index.db"), "exclusions");
    let engine = open(temp.path());
    let result = engine.rebuild_index(true).unwrap();
    assert!(result.folders_kept && result.settings_kept && !result.rules_kept);
    let rules = engine.with(|index| index.list_exclusions()).unwrap();
    assert!(rules.iter().any(|rule| rule.pattern == "node_modules"));
    drop((engine, files));
}

#[test]
fn a_file_that_is_not_an_index_at_all_gives_an_empty_one() {
    let temp = tempfile::tempdir().unwrap();
    drop(open(temp.path()));
    fs::write(temp.path().join("data/index.db"), vec![1_u8; 10_000]).unwrap();
    let engine = open(temp.path());
    let result = engine.rebuild_index(true).unwrap();
    assert_eq!(
        (result.folders, result.folders_kept, result.rules_kept),
        (0, false, false)
    );
    assert!(engine.with(|index| index.list_roots()).unwrap().is_empty());
    assert!(!temp.path().join("data/index-new.db").exists());
}

#[test]
fn damage_met_while_working_is_reported_from_then_on() {
    let setup = Setup::with_corpus(2000);
    let root = setup.add();
    setup.scan(&root);
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    // Opened while it was still sound.
    let engine = open(temp.path());
    damage(&temp.path().join("data/index.db"), "scan_errors");
    engine.with(|index| index.list_roots()).unwrap();
    let error = engine
        .with(|index| index.list_scan_errors(1, None))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::IndexDamaged);
    let next = engine.with(|index| index.get_settings()).unwrap_err();
    assert_eq!(next.code, ErrorCode::IndexDamaged);
    let result = engine.rebuild_index(true).unwrap();
    assert!(result.folders_kept && result.rules_kept && result.settings_kept);
    let setup = Setup {
        engine,
        temp,
        files,
    };
    setup.scan(&root);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

/// Runs one of the workers below in another process and ends it without warning after a while.
fn stop_after(worker: &str, folder: &Path, wait: Duration) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([worker, "--exact", "--ignored", "--nocapture"])
        .env("NEARFOLD_WORKER", folder)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The worker says when it is about to begin.
    let started = Instant::now();
    while !folder.join("begun").exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the worker did not begin"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(wait);
    let _ = child.kill();
    child.wait().unwrap();
    fs::remove_file(folder.join("begun")).unwrap();
}

fn worker_folder() -> Option<std::path::PathBuf> {
    std::env::var_os("NEARFOLD_WORKER").map(Into::into)
}

fn begin(folder: &Path) {
    fs::write(folder.join("begun"), "").unwrap();
}

#[test]
#[ignore = "run by the tests below, in a process of its own"]
fn worker_scan() {
    let Some(folder) = worker_folder() else {
        return;
    };
    let engine = open(&folder);
    begin(&folder);
    let job = engine.with(|index| index.start_scan(1)).unwrap();
    wait(&engine, job.id);
}

#[test]
#[ignore = "run by the tests below, in a process of its own"]
fn worker_copies() {
    let Some(folder) = worker_folder() else {
        return;
    };
    let engine = open(&folder);
    begin(&folder);
    let job = engine.with(|index| index.find_duplicates()).unwrap();
    wait(&engine, job.id);
}

#[test]
#[ignore = "run by the tests below, in a process of its own"]
fn worker_open() {
    let Some(folder) = worker_folder() else {
        return;
    };
    begin(&folder);
    drop(open(&folder));
}

#[test]
#[ignore = "run by the tests below, in a process of its own"]
fn worker_rebuild() {
    let Some(folder) = worker_folder() else {
        return;
    };
    let engine = open(&folder);
    begin(&folder);
    let _ = engine.rebuild_index(true);
}

/// Starts a moment apart, so that the stops fall in different places.
fn waits() -> impl Iterator<Item = Duration> {
    [0, 3, 8, 15, 30, 60, 120, 250]
        .into_iter()
        .map(Duration::from_millis)
}

#[test]
fn a_forced_stop_during_a_scan_loses_nothing() {
    let setup = Setup::with_corpus(4000);
    setup.add();
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    for wait in waits() {
        stop_after("worker_scan", temp.path(), wait);
        let engine = open(temp.path());
        let jobs = engine
            .with(|index| index.list_scan_jobs(None))
            .unwrap()
            .items;
        assert!(
            jobs.iter()
                .all(|job| !matches!(job.state, JobState::Running | JobState::Paused))
        );
    }
    let setup = Setup {
        engine: open(temp.path()),
        temp,
        files,
    };
    let root = setup
        .engine
        .with(|index| index.list_roots())
        .unwrap()
        .remove(0);
    setup.scan(&root);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn a_forced_stop_while_finding_copies_gives_the_same_answer_in_the_end() {
    let setup = Setup::with_corpus(4000);
    let root = setup.add();
    setup.scan(&root);
    let before = snapshot(&setup.files);
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    for wait in waits() {
        stop_after("worker_copies", temp.path(), wait);
        drop(open(temp.path()));
    }
    let answer = |engine: &Engine| {
        let job = engine.with(|index| index.find_duplicates()).unwrap();
        assert_eq!(wait(engine, job.id).state, JobState::Completed);
        engine
            .with(|index| {
                Ok((
                    index.duplicate_summary()?,
                    index.list_duplicate_groups(None)?.items,
                ))
            })
            .unwrap()
    };
    let engine = open(temp.path());
    let (summary, groups) = answer(&engine);
    assert!(summary.groups > 0 && !summary.outdated);

    let fresh = tempfile::tempdir().unwrap();
    let other = open(fresh.path());
    let root = other.with(|index| index.add_root(&files)).unwrap();
    let job = other.with(|index| index.start_scan(root.id)).unwrap();
    wait(&other, job.id);
    let (expected, expected_groups) = answer(&other);
    assert_eq!(
        (summary.groups, summary.extra_bytes),
        (expected.groups, expected.extra_bytes)
    );
    assert_eq!(groups.len(), expected_groups.len());
    assert_eq!(snapshot(&files), before);
}

const PLACE: &str = if cfg!(windows) {
    r"C:\somewhere"
} else {
    "/somewhere"
};

/// An index as version 1 left it, with enough in it for an upgrade to take a moment.
fn version_1(folder: &Path) {
    let data = folder.join("data");
    fs::create_dir_all(&data).unwrap();
    let old = Connection::open(data.join("index.db")).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql"))
        .unwrap();
    old.execute_batch(
        &"PRAGMA journal_mode = WAL; PRAGMA application_id = 0x4E464C44; PRAGMA user_version = 1;
         BEGIN;
         INSERT INTO scan_roots (id, path, added_ns) VALUES (1, 'PLACE', 1);
         INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);
         INSERT INTO app_settings VALUES ('index.ready', 'yes'), ('appearance.theme', 'dark');
         WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60000)
         INSERT INTO files (dir_id, name, size, quick_hash, added_scan)
             SELECT 1, 'file ' || i, i, randomblob(32), 1 FROM n;
         COMMIT;"
            .replace("PLACE", PLACE),
    )
    .unwrap();
}

#[test]
fn a_forced_stop_during_an_upgrade_leaves_a_usable_index() {
    for wait in waits() {
        let temp = tempfile::tempdir().unwrap();
        version_1(temp.path());
        stop_after("worker_open", temp.path(), wait);
        let engine = open(temp.path());
        let (roots, settings) = engine
            .with(|index| Ok((index.list_roots()?, index.get_settings()?)))
            .unwrap();
        assert_eq!(
            (roots[0].files, settings["appearance.theme"].as_str()),
            (60_000, "dark")
        );
        engine.with(|index| index.duplicate_summary()).unwrap();
    }
}

#[test]
fn a_forced_stop_during_a_rebuild_can_be_repeated() {
    for wait in waits() {
        let temp = tempfile::tempdir().unwrap();
        version_1(temp.path());
        drop(open(temp.path()));
        damage(&temp.path().join("data/index.db"), "files");
        stop_after("worker_rebuild", temp.path(), wait);
        // Either still damaged, and the rebuild can be asked for again, or already done.
        let engine = Engine::open(&temp.path().join("data"), SystemFolders::default()).unwrap();
        if let Err(error) = engine.with(|index| index.list_roots()) {
            assert_eq!(error.code, ErrorCode::IndexDamaged);
            engine.rebuild_index(true).unwrap();
        }
        let (roots, settings) = engine
            .with(|index| Ok((index.list_roots()?, index.get_settings()?)))
            .unwrap();
        assert_eq!(
            (roots.len(), settings["appearance.theme"].as_str()),
            (1, "dark")
        );
        assert_eq!(roots[0].display_path, PLACE);
    }
}
