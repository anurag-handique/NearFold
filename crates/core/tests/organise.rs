//! Moving files after approval. Only made-up files, in temporary folders. Whatever goes wrong, every file must
//! still be there with the same contents and date, and undoing must bring back the folder as it was.

mod common;

use common::*;
use nearfold_core::{
    ChangeState, Engine, ErrorCode, JobKind, JobState, Parts, Plan, ScanJob, SearchQuery, SortBy,
    SystemFolders,
};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const FILES: &[&str] = &[
    "report.pdf",
    "Notes äöü 語.txt",
    "photo.JPG",
    "song.mp3",
    "tool.exe",
    "link.lnk",
    "no type",
    "data.csv",
    "Work/inside.pdf",
];

fn setup() -> Setup {
    let setup = Setup::new();
    for name in FILES {
        setup.write(name, &format!("contents of {name}"));
    }
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    setup
}

/// The plan for the approved folder itself.
fn plan(engine: &Engine, by: SortBy) -> Plan {
    let folders = engine.loose_folders().unwrap();
    let top = folders
        .iter()
        .min_by_key(|folder| folder.display_path.len())
        .unwrap();
    engine.plan_moves(top.id, by).unwrap()
}

fn all(plan: &Plan) -> Vec<i64> {
    plan.items
        .iter()
        .filter(|item| item.problem.is_none())
        .map(|item| item.number)
        .collect()
}

fn run(engine: &Engine, plan: &Plan, numbers: &[i64]) -> ScanJob {
    let job = engine.approve_moves(plan.id, numbers).unwrap();
    wait(engine, job.id)
}

fn undo(engine: &Engine, change: i64) -> ScanJob {
    let job = engine.undo_change(change).unwrap();
    wait(engine, job.id)
}

fn wait_for_scans(engine: &Engine) {
    let started = Instant::now();
    loop {
        let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
        let busy = |state| matches!(state, JobState::Queued | JobState::Running);
        if !jobs.items.iter().any(|job| busy(job.state)) {
            return;
        }
        assert!(started.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Contents and date of every file, whatever its place.
fn contents(folder: &Path) -> Vec<(Vec<u8>, SystemTime)> {
    let mut all: Vec<_> = snapshot(folder).into_values().collect();
    all.sort();
    all
}

fn folders(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Why each file stayed, by its old name.
fn reasons(engine: &Engine, change: i64) -> BTreeMap<String, String> {
    engine
        .list_change_items(change, None)
        .unwrap()
        .items
        .into_iter()
        .filter_map(|item| Some((item.from, item.reason?)))
        .collect()
}

/// Puts every file in one tag.
fn tag_all(engine: &Engine) {
    for file in find(engine, &SearchQuery::default()) {
        engine
            .with(|index| index.set_file_groups(file.id, &[], &["all".into()], ""))
            .unwrap();
    }
}

fn names_in_tag(engine: &Engine) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor = None;
    let group = engine.with(|index| index.list_groups()).unwrap()[0].id;
    loop {
        let page = engine
            .with(|index| index.list_group_files(group, cursor.as_deref()))
            .unwrap();
        names.extend(page.items.into_iter().map(|item| item.file.name));
        cursor = page.next_cursor;
        if cursor.is_none() {
            names.sort();
            return names;
        }
    }
}

fn journal(setup: &Setup) -> Connection {
    Connection::open(setup.temp.path().join("data/changes.db")).unwrap()
}

#[test]
fn a_plan_changes_nothing_and_only_approved_files_move() {
    let setup = setup();
    let before = snapshot(&setup.files);
    let made = folders(&setup.files);
    let plan = plan(&setup.engine, SortBy::Type);
    let shown: Vec<_> = plan
        .items
        .iter()
        .map(|item| (item.name.as_str(), item.new_folder.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("data.csv", "Spreadsheets"),
            ("Notes äöü 語.txt", "Documents"),
            ("photo.JPG", "Pictures"),
            ("report.pdf", "Documents"),
            ("song.mp3", "Audio"),
        ]
    );
    assert_eq!(snapshot(&setup.files), before);
    assert_eq!(folders(&setup.files), made);
    assert!(!setup.temp.path().join("data/changes.db").exists());
    assert!(setup.engine.list_changes(None).unwrap().items.is_empty());

    // Nothing, an unknown number, and a plan that is not the last one.
    for (id, numbers) in [(plan.id, vec![]), (plan.id, vec![99]), (plan.id, vec![-1])] {
        let error = setup.engine.approve_moves(id, &numbers).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
    let error = setup.engine.approve_moves(plan.id + 1, &[0]).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(snapshot(&setup.files), before);

    let job = run(&setup.engine, &plan, &[1, 3]);
    assert_eq!(
        (job.state, job.files_seen, job.errors),
        (JobState::Completed, 2, 0)
    );
    assert!(setup.files.join("Documents/report.pdf").exists());
    assert!(setup.files.join("Documents/Notes äöü 語.txt").exists());
    for stays in [
        "photo.JPG",
        "song.mp3",
        "tool.exe",
        "link.lnk",
        "no type",
        "data.csv",
    ] {
        assert!(setup.files.join(stays).exists(), "{stays}");
    }
    assert_eq!(
        folders(&setup.files).len(),
        2,
        "only the folder needed was made"
    );
    assert_eq!(contents(&setup.files).len(), before.len());
    // A plan is used up.
    assert!(setup.engine.approve_moves(plan.id, &[0]).is_err());

    // Search knows the new places without being asked.
    wait_for_scans(&setup.engine);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));

    let change = &setup.engine.list_changes(None).unwrap().items[0];
    assert_eq!(
        (change.state, change.moved, change.kept, change.returned),
        (ChangeState::Ended, 2, 0, 0)
    );
    let job = undo(&setup.engine, change.id);
    assert_eq!((job.state, job.files_seen), (JobState::Completed, 2));
    assert_eq!(snapshot(&setup.files), before);
    assert_eq!(
        folders(&setup.files),
        made,
        "the empty folder is gone again"
    );
    let error = setup.engine.undo_change(change.id).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    wait_for_scans(&setup.engine);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn files_can_be_sorted_by_month() {
    let setup = setup();
    let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_710_504_000); // 15 March 2024, noon
    let file = fs::File::options()
        .write(true)
        .open(setup.files.join("report.pdf"))
        .unwrap();
    file.set_modified(date).unwrap();
    drop(file);
    setup.scan(&setup.engine.with(|index| index.list_roots()).unwrap()[0]);
    let plan = plan(&setup.engine, SortBy::Month);
    let item = plan.items.iter().find(|item| item.name == "report.pdf");
    assert_eq!(item.unwrap().new_folder, "2024-03");
    let before = snapshot(&setup.files);
    run(&setup.engine, &plan, &all(&plan));
    assert!(setup.files.join("2024-03/report.pdf").exists());
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    undo(&setup.engine, change);
    assert_eq!(snapshot(&setup.files), before);
}

#[test]
fn a_taken_name_is_never_replaced() {
    let setup = setup();
    let other = setup.write("Documents/report.pdf", "another report");
    setup.write("Documents/REPORT (2).pdf", "a third");
    let before = snapshot(&setup.files);
    let plan = plan(&setup.engine, SortBy::Type);
    let item = plan
        .items
        .iter()
        .find(|item| item.name == "report.pdf")
        .unwrap();
    assert!(item.renamed);
    if cfg!(windows) {
        // Windows does not tell capitals apart.
        assert_eq!(item.new_name, "report (3).pdf");
    }
    // The name is taken after all, between the plan and the move.
    let late = setup.write(&format!("Documents/{}", item.new_name), "came later");
    setup.write("Pictures/photo.JPG", "came later too");
    let job = run(&setup.engine, &plan, &all(&plan));
    assert_eq!((job.state, job.errors), (JobState::Completed, 2));
    assert_eq!(fs::read(&other).unwrap(), b"another report");
    assert_eq!(fs::read(&late).unwrap(), b"came later");
    assert!(setup.files.join("report.pdf").exists());
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    let why = reasons(&setup.engine, change);
    assert_eq!(why["report.pdf"], "name_taken");
    assert_eq!(why["photo.JPG"], "name_taken");
    undo(&setup.engine, change);
    for (path, state) in before {
        assert_eq!(fs::read(&path).unwrap(), state.0, "{}", path.display());
    }
    // Not ours, so undoing leaves it.
    assert!(late.exists());
}

#[test]
fn undoing_never_replaces_a_file_either() {
    let setup = setup();
    let plan = plan(&setup.engine, SortBy::Type);
    run(&setup.engine, &plan, &all(&plan));
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    let newer = setup.write("report.pdf", "a new one with the old name");
    // Edited and deleted since.
    let edited = setup.write("Documents/Notes äöü 語.txt", "edited after the move");
    fs::remove_file(setup.files.join("Audio/song.mp3")).unwrap();
    // Somebody else's file in a folder that Nearfold made.
    let guest = setup.write("Pictures/guest.png", "not moved by Nearfold");
    let job = undo(&setup.engine, change);
    assert_eq!((job.files_seen, job.errors), (3, 2));
    assert_eq!(fs::read(&newer).unwrap(), b"a new one with the old name");
    assert!(setup.files.join("Documents/report.pdf").exists());
    assert!(!edited.exists());
    assert_eq!(
        fs::read(setup.files.join("Notes äöü 語.txt")).unwrap(),
        b"edited after the move"
    );
    assert!(guest.exists());
    assert!(!setup.files.join("Spreadsheets").exists());
    let why = reasons(&setup.engine, change);
    assert_eq!(why["report.pdf"], "name_taken");
    assert_eq!(why["song.mp3"], "not_found");
    // Once the name is free, undoing works for the rest.
    fs::remove_file(&newer).unwrap();
    assert_eq!(undo(&setup.engine, change).files_seen, 1);
    assert!(setup.files.join("report.pdf").exists());
}

#[test]
fn a_file_that_changed_since_the_plan_stays() {
    let setup = setup();
    let plan = plan(&setup.engine, SortBy::Type);
    setup.write("report.pdf", "edited, and longer than it was before");
    fs::remove_file(setup.files.join("song.mp3")).unwrap();
    let job = run(&setup.engine, &plan, &all(&plan));
    assert_eq!((job.files_seen, job.errors), (3, 2));
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    let why = reasons(&setup.engine, change);
    assert_eq!(why["report.pdf"], "changed");
    assert_eq!(why["song.mp3"], "not_found");
    assert!(setup.files.join("report.pdf").exists());
}

#[test]
fn links_are_not_followed_to_another_place() {
    let setup = setup();
    let outside = setup.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let plan = plan(&setup.engine, SortBy::Type);
    // A folder that was not there when the plan was made is now a link.
    link_folder(&setup.files.join("Documents"), &outside);
    fs::write(setup.files.join("Audio"), "a file where a folder should be").unwrap();
    let job = run(&setup.engine, &plan, &all(&plan));
    assert_eq!((job.files_seen, job.errors), (2, 3));
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    let why = reasons(&setup.engine, change);
    assert_eq!(why["report.pdf"], "link_skipped");
    assert_eq!(why["song.mp3"], "no_folder");
    // With the link there from the start no plan is made.
    let folder = setup.engine.loose_folders().unwrap()[0].id;
    wait_for_scans(&setup.engine);
    let error = setup.engine.plan_moves(folder, SortBy::Type).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotAllowed);
}

#[test]
fn a_file_already_in_a_folder_for_its_type_is_not_moved_again() {
    let setup = Setup::new();
    for name in [
        "pictures/Screenshots/one.png",
        "pictures/Screenshots/two.jpg",
        "pictures/Screenshots/notes.txt",
        "Music/a.mp3",
        "Music/b.mp3",
    ] {
        setup.write(name, name);
    }
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    let mut planned = Vec::new();
    for folder in setup.engine.loose_folders().unwrap() {
        let plan = setup.engine.plan_moves(folder.id, SortBy::Type).unwrap();
        planned.extend(plan.items.into_iter().map(|item| item.name));
    }
    assert_eq!(planned, ["notes.txt"]);
}

#[test]
fn a_folder_of_one_kind_is_already_organised() {
    let setup = Setup::new();
    for name in ["Holiday/one.png", "Holiday/two.jpg", "Holiday/tool.exe"] {
        setup.write(name, name);
    }
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    let folder = setup.engine.loose_folders().unwrap()[0].id;
    for by in [SortBy::Type, SortBy::Month] {
        assert!(
            setup
                .engine
                .plan_moves(folder, by)
                .unwrap()
                .items
                .is_empty()
        );
    }
}

#[test]
fn organising_the_new_folder_again_moves_nothing() {
    let setup = Setup::new();
    setup.write("one.png", "one");
    setup.write("two.pdf", "two");
    setup.write("three.png", "three");
    let root = setup.add();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    let first = plan(&setup.engine, SortBy::Type);
    assert_eq!(run(&setup.engine, &first, &all(&first)).files_seen, 3);
    wait_for_scans(&setup.engine);
    let folders = setup.engine.loose_folders().unwrap();
    assert_eq!(folders.len(), 1);
    let again = setup
        .engine
        .plan_moves(folders[0].id, SortBy::Type)
        .unwrap();
    assert!(again.items.is_empty());
}

#[cfg(windows)]
#[test]
fn a_file_in_use_stays_and_the_others_move() {
    use std::os::windows::fs::OpenOptionsExt;
    let setup = setup();
    let plan = plan(&setup.engine, SortBy::Type);
    // As Word does it: others may read, but not move or delete.
    let open = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(setup.files.join("report.pdf"))
        .unwrap();
    let job = run(&setup.engine, &plan, &all(&plan));
    assert_eq!((job.files_seen, job.errors), (4, 1));
    let change = setup.engine.list_changes(None).unwrap().items[0].id;
    assert_eq!(reasons(&setup.engine, change)["report.pdf"], "in_use");
    drop(open);
}

/// Stops at an exact step, by letting the journal refuse to write it. This is also what a full disk does.
#[test]
fn a_stop_at_any_step_loses_nothing_and_can_be_undone() {
    let steps = [
        ("folders", "INSERT ON folders", false),
        (
            "moving",
            "UPDATE ON items WHEN new.state = 'moving' AND old.id = 3",
            false,
        ),
        (
            "moved",
            "UPDATE ON items WHEN new.state = 'moved' AND old.id = 3",
            false,
        ),
        (
            "returning",
            "UPDATE ON items WHEN new.state = 'returning' AND old.id = 3",
            true,
        ),
        (
            "returned",
            "UPDATE ON items WHEN new.state = 'returned' AND old.id = 3",
            true,
        ),
    ];
    for (step, when, undoing) in steps {
        let setup = setup();
        let before = snapshot(&setup.files);
        let made = folders(&setup.files);
        let refuse =
            format!("CREATE TRIGGER refuse BEFORE {when} BEGIN SELECT raise(ABORT, 'full'); END");
        // An empty journal, so that the rule is there from the first move on.
        let first = plan(&setup.engine, SortBy::Type);
        run(&setup.engine, &first, &all(&first));
        let change = setup.engine.list_changes(None).unwrap().items[0].id;
        if undoing {
            journal(&setup).execute_batch(&refuse).unwrap();
            assert_eq!(
                undo(&setup.engine, change).state,
                JobState::Failed,
                "{step}"
            );
        } else {
            undo(&setup.engine, change);
            wait_for_scans(&setup.engine);
            journal(&setup)
                .execute_batch(&refuse.replace("old.id = 3", "old.id = 8"))
                .unwrap();
            let again = plan(&setup.engine, SortBy::Type);
            let job = run(&setup.engine, &again, &all(&again));
            assert_eq!(job.state, JobState::Failed, "{step}");
        }
        assert_eq!(contents(&setup.files), {
            let mut all: Vec<_> = before.values().cloned().collect();
            all.sort();
            all
        });
        journal(&setup)
            .execute_batch("DROP TRIGGER refuse")
            .unwrap();
        let last = setup.engine.list_changes(None).unwrap().items[0].clone();
        assert_eq!(last.state, ChangeState::Ended);
        if last.moved > 0 {
            let job = undo(&setup.engine, last.id);
            assert_eq!((job.state, job.errors), (JobState::Completed, 0), "{step}");
        }
        assert_eq!(snapshot(&setup.files), before, "{step}");
        if step != "folders" {
            assert_eq!(folders(&setup.files), made, "{step}");
        }
    }
}

#[test]
#[ignore = "run by the test below, in a process of its own"]
fn worker_moves() {
    let Some(folder) = std::env::var_os("NEARFOLD_WORKER").map(PathBuf::from) else {
        return;
    };
    let engine = open(&folder);
    let last = engine.list_changes(None).unwrap().items.into_iter().next();
    fs::write(folder.join("begun"), "").unwrap();
    let job = match last.filter(|change| change.moved > 0) {
        Some(change) => engine.undo_change(change.id).unwrap(),
        None => {
            let plan = plan(&engine, SortBy::Type);
            engine.approve_moves(plan.id, &all(&plan)).unwrap()
        }
    };
    wait(&engine, job.id);
}

/// The process is ended without warning, at many different moments, while moving and while undoing.
#[test]
fn a_killed_process_leaves_every_file_and_can_be_undone() {
    let setup = Setup::new();
    for number in 0..150 {
        let kind = ["pdf", "jpg", "mp3", "csv"][number % 4];
        setup.write(
            &format!("file {number}.{kind}"),
            &format!("contents {number}"),
        );
    }
    let root = setup.add();
    setup.scan(&root);
    tag_all(&setup.engine);
    let before = snapshot(&setup.files);
    let expected = contents(&setup.files);
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    let mut partial = 0;
    for round in 0..12_u64 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["worker_moves", "--exact", "--ignored"])
            .env("NEARFOLD_WORKER", temp.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !temp.path().join("begun").exists() {
            assert!(started.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(1));
        }
        if round % 2 == 0 {
            // From the first file that moves, however busy the computer is.
            let still_here = || {
                let entries = fs::read_dir(&files).unwrap();
                entries
                    .filter(|entry| entry.as_ref().unwrap().path().extension().is_some())
                    .count()
            };
            let at_first = still_here();
            while still_here() == at_first && child.try_wait().unwrap().is_none() {
                assert!(started.elapsed() < Duration::from_secs(60));
            }
            std::thread::sleep(Duration::from_millis(round * 5));
        } else {
            std::thread::sleep(Duration::from_millis(10 + round * 17));
        }
        let _ = child.kill();
        child.wait().unwrap();
        fs::remove_file(temp.path().join("begun")).unwrap();
        assert_eq!(contents(&files), expected, "round {round}");
        let engine = open(temp.path());
        // The scan that waited for the move goes on by itself, so search knows where the files are.
        wait_for_scans(&engine);
        assert_eq!(indexed(&engine), on_disk(&files), "round {round}");
        assert_eq!(names_in_tag(&engine).len(), 150, "round {round}");
        for change in engine.list_changes(None).unwrap().items {
            assert_eq!(change.state, ChangeState::Ended);
            partial += i32::from(change.moved > 0 && change.moved < 150);
        }
        // Some rounds end with everything back, the others go on from where the stop left them.
        if round % 3 == 2 {
            for change in engine.list_changes(None).unwrap().items {
                if change.moved > 0 {
                    let job = undo(&engine, change.id);
                    assert_eq!((job.state, job.errors), (JobState::Completed, 0));
                }
            }
            assert_eq!(snapshot(&files), before, "round {round}");
            assert!(folders(&files).is_empty());
            wait_for_scans(&engine);
        }
    }
    println!("stopped part of the way {partial} times");
    assert!(partial > 0, "no stop came while files were moving");
}

#[test]
fn a_stopped_move_does_not_go_on_by_itself() {
    let setup = setup();
    let before = snapshot(&setup.files);
    let plan = plan(&setup.engine, SortBy::Type);
    // Closed right after the approval.
    setup.engine.approve_moves(plan.id, &all(&plan)).unwrap();
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    let at_close = snapshot(&files);
    let engine = open(temp.path());
    wait_for_scans(&engine);
    assert_eq!(snapshot(&files), at_close);
    let change = engine.list_changes(None).unwrap().items[0].clone();
    assert_eq!(
        (change.state, change.moved + change.kept),
        (ChangeState::Ended, 5)
    );
    if change.moved > 0 {
        undo(&engine, change.id);
    }
    assert_eq!(snapshot(&files), before);
    // Deleting the index deletes the names in the journal too.
    engine.reset_index(true).unwrap();
    assert!(!temp.path().join("data/changes.db").exists());
}

#[test]
fn a_move_waits_for_other_jobs_and_they_wait_for_it() {
    let setup = setup();
    let engine = &setup.engine;
    let root = engine.with(|index| index.list_roots()).unwrap()[0].id;
    let plan = plan(engine, SortBy::Type);
    let before = snapshot(&setup.files);
    // Enough new files that the scan does not end before it is paused.
    nearfold_corpus::generate(&setup.files.join("more"), 2000, 1).unwrap();
    let scan = engine.with(|index| index.start_scan(root)).unwrap();
    engine.with(|index| index.pause_scan(scan.id)).unwrap();
    let copies = engine.with(|index| index.find_duplicates()).unwrap();
    let moves = engine.approve_moves(plan.id, &all(&plan)).unwrap();
    assert_eq!(
        (moves.kind, moves.state),
        (JobKind::Moves, JobState::Queued)
    );
    // Only one move at a time, also while it waits.
    let again = engine.undo_change(1).unwrap_err();
    assert_eq!(again.code, ErrorCode::AlreadyRunning);
    std::thread::sleep(Duration::from_millis(100));
    for (path, file) in &before {
        assert_eq!(&fs::read(path).unwrap(), &file.0);
    }
    engine.with(|index| index.resume_scan(scan.id)).unwrap();
    let started = Instant::now();
    loop {
        let jobs = engine.with(|index| index.list_scan_jobs(None)).unwrap();
        let with = |state| jobs.items.iter().filter(move |job| job.state == state);
        assert!(
            with(JobState::Running).count() <= 1,
            "two jobs ran together"
        );
        if with(JobState::Running)
            .chain(with(JobState::Queued))
            .count()
            == 0
        {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(120));
    }
    let ended = |job: &ScanJob| {
        let job = engine.with(|index| index.scan_job(job.id)).unwrap();
        assert_eq!(job.state, JobState::Completed);
        job.finished_ms.unwrap()
    };
    assert!(ended(&scan) <= ended(&copies) && ended(&copies) <= ended(&moves));
    assert!(setup.files.join("Documents/report.pdf").exists());
}

#[test]
fn moves_can_be_undone_after_the_index_was_rebuilt() {
    let setup = setup();
    tag_all(&setup.engine);
    let names = names_in_tag(&setup.engine);
    let before = snapshot(&setup.files);
    let plan = plan(&setup.engine, SortBy::Type);
    run(&setup.engine, &plan, &all(&plan));
    wait_for_scans(&setup.engine);
    assert_eq!(names_in_tag(&setup.engine), names);
    let Setup {
        engine,
        temp,
        files,
    } = setup;
    drop(engine);
    damage(&temp.path().join("data/index.db"), "files");
    let engine = open(temp.path());
    assert!(engine.with(|index| index.list_roots()).is_err());
    engine.rebuild_index(true).unwrap();
    let root = engine.with(|index| index.list_roots()).unwrap()[0].id;
    let scan = engine.with(|index| index.start_scan(root)).unwrap();
    wait(&engine, scan.id);
    assert_eq!(names_in_tag(&engine), names);
    let change = engine.list_changes(None).unwrap().items[0].id;
    assert_eq!(undo(&engine, change).state, JobState::Completed);
    wait_for_scans(&engine);
    assert_eq!(snapshot(&files), before);
    assert_eq!(indexed(&engine), on_disk(&files));
    assert_eq!(names_in_tag(&engine), names);
}

#[test]
fn every_change_is_listed_newest_first_page_by_page() {
    let setup = setup();
    let plan = plan(&setup.engine, SortBy::Type);
    run(&setup.engine, &plan, &all(&plan));
    wait_for_scans(&setup.engine);
    let connection = journal(&setup);
    for _ in 0..104 {
        connection
            .execute_batch(
                "INSERT INTO changes (kind, root, folder, created_ns) SELECT kind, root, folder, created_ns FROM changes LIMIT 1;
                 INSERT INTO items (change_id, from_path, to_path, size, state) VALUES (last_insert_rowid(), 'a', 'b/a', 1, 'returned');",
            )
            .unwrap();
    }
    drop(connection);
    let (mut ids, mut cursor, mut pages) = (Vec::new(), None::<String>, 0);
    loop {
        let page = setup.engine.list_changes(cursor.as_deref()).unwrap();
        ids.extend(page.items.iter().map(|change| change.id));
        pages += 1;
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!((ids, pages), ((1..=105).rev().collect(), 3));
    let error = setup.engine.list_changes(Some("x")).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

/// A version for trying things on made-up files refuses every other folder.
#[test]
fn a_test_version_can_only_use_its_own_folder() {
    let temp = tempfile::tempdir().unwrap();
    let (only, other) = (temp.path().join("made up"), temp.path().join("other"));
    for folder in [&only, &other] {
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join("a.pdf"), "a").unwrap();
        fs::write(folder.join("b.jpg"), "b").unwrap();
    }
    let data = temp.path().join("data");
    // Added before by a version without the limit.
    let engine = Engine::open(&data, SystemFolders::default()).unwrap();
    let root = engine.with(|index| index.add_root(&other)).unwrap();
    let job = engine.with(|index| index.start_scan(root.id)).unwrap();
    wait(&engine, job.id);
    drop(engine);
    let parts = Parts {
        only: Some(only.clone()),
        ..Parts::default()
    };
    let engine = Engine::open_with(&data, SystemFolders::default(), parts).unwrap();
    let shown = plan(&engine, SortBy::Type);
    let refused = engine.approve_moves(shown.id, &all(&shown)).unwrap_err();
    assert_eq!(refused.code, ErrorCode::NotAllowed);
    assert!(other.join("a.pdf").is_file() && other.join("b.jpg").is_file());
    engine.with(|index| index.remove_root(root.id)).unwrap();
    for wrong in [&other, &only.join("inside"), &temp.path().to_path_buf()] {
        let refused = engine.with(|index| index.add_root(wrong)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NotAllowed, "{}", wrong.display());
    }
    let root = engine.with(|index| index.add_root(&only)).unwrap();
    let job = engine.with(|index| index.start_scan(root.id)).unwrap();
    wait(&engine, job.id);
    let shown = plan(&engine, SortBy::Type);
    let job = run(&engine, &shown, &all(&shown));
    assert_eq!(job.state, JobState::Completed);
    assert!(only.join("Documents").join("a.pdf").is_file());
}
