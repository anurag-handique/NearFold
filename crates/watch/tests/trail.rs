//! Where files went, with the real index and real scans.

use nearfold_core::{Engine, ExclusionKind, JobState, SystemFolders};
use nearfold_watch::*;
use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Setup {
    engine: Engine,
    index: Connection,
    top: PathBuf,
    // After the rest: Windows cannot delete the folder while the index in it is open.
    _temp: tempfile::TempDir,
}

impl Setup {
    /// Approved folders "one" and "two".
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(temp.path()).unwrap();
        for folder in ["data", "one", "two"] {
            fs::create_dir(top.join(folder)).unwrap();
        }
        let engine = Engine::open(&top.join("data"), SystemFolders::default()).unwrap();
        for folder in ["one", "two"] {
            engine
                .with(|index| index.add_root(&top.join(folder)))
                .unwrap();
        }
        let path = engine.with(|index| Ok(index.privacy_status())).unwrap();
        let index = Connection::open(path.index_path).unwrap();
        index.busy_timeout(Duration::from_secs(10)).unwrap();
        index.pragma_update(None, "foreign_keys", true).unwrap();
        index.execute_batch(TRAIL_SQL).unwrap();
        Self {
            engine,
            index,
            top,
            _temp: temp,
        }
    }

    fn wait(&self, job: i64) {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let state = self.engine.with(|index| index.scan_job(job)).unwrap().state;
            match state {
                JobState::Completed => return,
                JobState::Queued | JobState::Running if Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn scan(&self) {
        for root in self.engine.with(|index| index.list_roots()).unwrap() {
            let job = self.engine.with(|index| index.start_scan(root.id)).unwrap();
            self.wait(job.id);
        }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.top.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn rename(&self, from: &str, to: &str) {
        let to = self.top.join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.top.join(from), to).unwrap();
    }

    fn ask(&self, text: &str) -> Vec<Answer> {
        where_is(&self.index, text, 10).unwrap()
    }

    /// The name of a listed file and the folder it is in.
    fn place(&self, file: i64) -> (String, String) {
        let found = self.engine.with(|index| index.get_file(file)).unwrap().file;
        let folder = PathBuf::from(found.display_folder);
        (
            found.name,
            folder.file_name().unwrap().to_string_lossy().into_owned(),
        )
    }

    fn count(&self) -> i64 {
        self.index
            .query_row("SELECT count(*) FROM trail", [], |row| row.get(0))
            .unwrap()
    }
}

fn pair(name: &str, folder: &str) -> (String, String) {
    (name.into(), folder.into())
}

#[test]
fn a_moved_and_renamed_file_is_found_by_its_old_names() {
    let setup = Setup::new();
    setup.write("one/Proposal ä.docx", "text");
    setup.write("one/other.txt", "x");
    setup.scan();
    setup.scan();
    assert_eq!(setup.count(), 0, "a scan without changes leaves no trail");
    setup.rename("one/Proposal ä.docx", "one/Work/draft.docx");
    setup.scan();
    setup.rename("one/Work/draft.docx", "one/Old/final.docx");
    setup.scan();
    for (text, name, folder) in [
        ("PROPOSAL Ä", "Proposal ä.docx", "one"),
        ("draft", "draft.docx", "Work"),
    ] {
        let answers = setup.ask(text);
        assert_eq!(answers.len(), 1, "{text}");
        assert_eq!(answers[0].name, name);
        assert!(answers[0].display_folder.ends_with(folder));
        assert!(answers[0].noticed_ns > 1_600_000_000_000_000_000);
        let Now::Moved(file) = answers[0].now else {
            panic!("{answers:?}");
        };
        assert_eq!(setup.place(file), pair("final.docx", "Old"));
    }
    assert!(setup.ask("other").is_empty());
    assert!(setup.ask(" ").is_empty());
}

#[test]
fn a_deleted_file_is_not_found_and_not_called_deleted() {
    let setup = Setup::new();
    setup.write("one/first.txt", "some text");
    setup.scan();
    setup.rename("one/first.txt", "one/second.txt");
    setup.scan();
    fs::remove_file(setup.top.join("one/second.txt")).unwrap();
    // The first scan marks it as missing, the second one deletes its row.
    for _ in 0..3 {
        setup.scan();
        assert_eq!(setup.ask("second")[0].now, Now::NotListed);
        assert_eq!(setup.ask("first")[0].now, Now::NotListed);
    }
    // A new file may get the number of the old row. It must not be mistaken for it.
    setup.write("one/unrelated.txt", "something else entirely");
    setup.scan();
    assert_eq!(setup.ask("first")[0].now, Now::NotListed);
}

#[test]
fn a_file_that_comes_back_leaves_no_trail() {
    let setup = Setup::new();
    setup.write("one/a.txt", "text");
    setup.write("one/b.txt", "text");
    setup.scan();
    setup.rename("one/a.txt", "hidden.txt");
    setup.scan();
    assert_eq!(setup.ask("a.txt")[0].now, Now::NotListed);
    setup.rename("hidden.txt", "one/a.txt");
    setup.scan();
    assert!(setup.ask("a.txt").is_empty());
}

#[test]
fn a_move_to_another_approved_folder_is_found_whichever_is_scanned_first() {
    for (from, to) in [("one", "two"), ("two", "one")] {
        let setup = Setup::new();
        setup.write(&format!("{from}/plan.txt"), "the plan");
        setup.scan();
        setup.rename(&format!("{from}/plan.txt"), &format!("{to}/x/new name.txt"));
        setup.scan();
        setup.scan();
        let answers = setup.ask("plan");
        let Now::Maybe(matches) = &answers[0].now else {
            panic!("{answers:?}");
        };
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].evidence, Evidence::SameFile);
        assert_eq!(setup.place(matches[0].file), pair("new name.txt", "x"));
    }
}

#[test]
fn weaker_evidence_is_named_for_what_it_is() {
    let setup = Setup::new();
    setup.write("one/report.txt", "the same contents");
    setup.write("one/copy.txt", "the same contents");
    setup.scan();
    let job = setup.engine.with(|index| index.find_duplicates()).unwrap();
    setup.wait(job.id);
    // As after moving to another drive: a new file with the old name and date, and the old one gone.
    let old = setup.top.join("one/report.txt");
    let date = fs::metadata(&old).unwrap().modified().unwrap();
    setup.write("two/Report.txt", "the same contents");
    let new = fs::File::options()
        .write(true)
        .open(setup.top.join("two/Report.txt"))
        .unwrap();
    new.set_modified(date).unwrap();
    drop(new);
    fs::remove_file(old).unwrap();
    setup.scan();
    let Now::Maybe(matches) = setup.ask("report").remove(0).now else {
        panic!();
    };
    let found: Vec<_> = matches
        .iter()
        .map(|one| (one.evidence, setup.place(one.file).0))
        .collect();
    assert_eq!(
        found,
        [
            (Evidence::SameContents, "copy.txt".into()),
            (Evidence::SameNameSizeAndDate, "Report.txt".into())
        ]
    );
}

#[test]
fn the_trail_goes_with_its_folder_and_can_be_cut() {
    let setup = Setup::new();
    for name in ["a", "b", "c"] {
        setup.write(&format!("one/{name}.txt"), name);
        setup.write(&format!("two/{name}.txt"), name);
    }
    setup.scan();
    for name in ["a", "b", "c"] {
        for folder in ["one", "two"] {
            setup.rename(
                &format!("{folder}/{name}.txt"),
                &format!("{folder}/x/{name}{name}.txt"),
            );
        }
    }
    setup.scan();
    fs::remove_file(setup.top.join("one/x/aa.txt")).unwrap();
    setup.scan();
    setup.scan();
    assert_eq!(setup.count(), 7);
    let now = 1_000 * 86_400_000_000_000;
    tidy(&setup.index, now, 100_000, 100).unwrap();
    assert_eq!(setup.count(), 7);
    forget(&setup.index, |_, folder, name| {
        folder == "x" && name == "aa.txt"
    })
    .unwrap();
    assert_eq!(setup.count(), 5, "and what led there");
    tidy(&setup.index, now, 100_000, 4).unwrap();
    assert_eq!(setup.count(), 4);

    let roots = setup.engine.with(|index| index.list_roots()).unwrap();
    setup
        .engine
        .with(|index| index.remove_root(roots[1].id))
        .unwrap();
    let left: Vec<i64> = setup
        .index
        .prepare("SELECT DISTINCT root_id FROM trail")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(left, [roots[0].id], "removing a folder is no loss of files");
    clear(&setup.index).unwrap();
    assert_eq!(setup.count(), 0);
}

#[test]
fn a_skipped_file_is_only_no_longer_listed() {
    let setup = Setup::new();
    setup.write("one/Private/diary.txt", "text");
    setup.scan();
    setup
        .engine
        .with(|index| index.add_exclusion(None, ExclusionKind::DirName, "Private"))
        .unwrap();
    setup.scan();
    assert_eq!(setup.ask("diary")[0].now, Now::NotListed);
    forget(&setup.index, |_, folder, _| {
        folder.split('/').any(|part| part == "Private")
    })
    .unwrap();
    assert!(setup.ask("diary").is_empty());
}

/// The whole way: nothing is missed while watching, during a pause or while the app was closed.
#[test]
fn watching_keeps_the_index_up_to_date() {
    let setup = Setup::new();
    let root = setup.engine.with(|index| index.list_roots()).unwrap()[0].id;
    let run = |watcher: &mut Watcher, wanted: &str| {
        let end = Instant::now() + Duration::from_secs(30);
        let bell = watcher.bell();
        loop {
            for id in watcher.due(Instant::now()) {
                let job = setup.engine.with(|index| index.start_scan(id)).unwrap();
                setup.wait(job.id);
                watcher.finished(id, CheckEnd::Complete, Instant::now());
            }
            let query = nearfold_core::SearchQuery {
                text: wanted.into(),
                ..Default::default()
            };
            let found = setup
                .engine
                .with(|index| index.search_files(&query))
                .unwrap();
            if found.items.len() == 1 {
                return;
            }
            assert!(Instant::now() < end, "{wanted} was missed");
            let next = watcher.next(Instant::now());
            bell.wait(next.min(Duration::from_millis(200)));
        }
    };
    let start = || {
        let timing = Timing {
            quiet: Duration::from_millis(50),
            gap: Duration::from_millis(50),
            ..Timing::default()
        };
        let mut watcher = Watcher::new(Box::new(System), timing);
        watcher.watch(
            root,
            &setup.top.join("one"),
            Ignore::default(),
            Instant::now(),
        );
        watcher
    };
    setup.write("one/before.txt", "1");
    let mut watcher = start();
    run(&mut watcher, "before");
    setup.write("one/a/b/while.txt", "1");
    run(&mut watcher, "while");
    watcher.pause();
    setup.write("one/paused.txt", "1");
    watcher.resume(Instant::now());
    run(&mut watcher, "paused");
    drop(watcher);
    setup.write("one/closed.txt", "1");
    run(&mut start(), "closed");
}
