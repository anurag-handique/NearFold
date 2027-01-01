mod common;

use common::*;
use nearfold_core::{JobState, RootStatus};
use std::fs;
use std::time::{Duration, SystemTime};

fn id(setup: &Setup, name: &str) -> i64 {
    let rows = setup.find(name);
    assert_eq!(rows.len(), 1, "{name}: {rows:?}");
    rows[0].id
}

#[test]
fn new_changed_moved_and_removed_files_are_found() {
    let setup = Setup::new();
    for name in [
        "same.txt",
        "changed.txt",
        "old/moved.txt",
        "deleted.txt",
        "renamed.txt",
    ] {
        setup.write(name, name);
    }
    for number in 0..5 {
        setup.write(
            &format!("folder/sub/inner{number}.txt"),
            &number.to_string(),
        );
    }
    let root = setup.add();
    setup.scan(&root);
    let ids = ["same", "changed", "moved", "renamed.txt", "inner3"].map(|name| id(&setup, name));

    setup.write("new.txt", "new");
    setup.write("changed.txt", "different length");
    fs::create_dir(setup.files.join("place")).unwrap();
    fs::rename(
        setup.files.join("old/moved.txt"),
        setup.files.join("place/moved.txt"),
    )
    .unwrap();
    fs::rename(
        setup.files.join("renamed.txt"),
        setup.files.join("another name.txt"),
    )
    .unwrap();
    fs::rename(setup.files.join("folder"), setup.files.join("place/folder")).unwrap();
    fs::remove_file(setup.files.join("deleted.txt")).unwrap();

    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
    // The same rows as before, so anything attached to a file later will follow it.
    let after = ["same", "changed", "moved", "another", "inner3"].map(|name| id(&setup, name));
    assert_eq!(after, ids);
    assert!(setup.find("moved")[0].display_folder.ends_with("place"));
    assert!(setup.find("deleted").is_empty());

    // And once more, when the removed file is forgotten altogether.
    setup.scan(&root);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}

#[test]
fn a_copy_that_replaces_a_file_with_the_same_size_and_date_is_not_a_move() {
    let setup = Setup::new();
    let time = SystemTime::now() - Duration::from_secs(5000);
    let stamp = |path| {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
    };
    stamp(setup.write("one.txt", "same size")).unwrap();
    let root = setup.add();
    setup.scan(&root);
    let first = id(&setup, "one");
    // A copy has its own file ID, so it is a new file even though size and date match.
    stamp(setup.write("two.txt", "same size")).unwrap();
    fs::remove_file(setup.files.join("one.txt")).unwrap();
    setup.scan(&root);
    assert_eq!(setup.names(""), ["two.txt"]);
    assert_ne!(id(&setup, "two"), first);
}

#[test]
fn a_file_that_comes_back_is_found_again() {
    let setup = Setup::new();
    let path = setup.write("back.txt", "x");
    let away = setup.temp.path().join("away.txt");
    let root = setup.add();
    setup.scan(&root);
    let first = id(&setup, "back");
    fs::rename(&path, &away).unwrap();
    setup.scan(&root);
    assert!(setup.find("back").is_empty());
    fs::rename(&away, &path).unwrap();
    setup.scan(&root);
    assert_eq!(id(&setup, "back"), first);
}

#[test]
fn a_missing_root_keeps_its_entries_and_says_why() {
    let setup = Setup::with_corpus(200);
    let root = setup.add();
    setup.scan(&root);
    let before = indexed(&setup.engine);
    let away = setup.temp.path().join("unplugged");
    fs::rename(&setup.files, &away).unwrap();

    let job = setup.scan(&root);
    assert_eq!(job.state, JobState::Failed);
    assert_eq!(setup.reasons(&job)[0].0, "root_unavailable");
    assert_eq!(indexed(&setup.engine), before);
    assert!(setup.find("").iter().all(|row| row.missing));
    let status = |setup: &Setup| setup.engine.with(|index| index.list_roots()).unwrap()[0].status;
    assert_eq!(status(&setup), RootStatus::Unavailable);

    fs::rename(&away, &setup.files).unwrap();
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(status(&setup), RootStatus::Ready);
    assert_eq!(indexed(&setup.engine), before);
    assert!(setup.find("").iter().all(|row| !row.missing));
}

/// Takes away the right to list a folder, and gives it back even if the test fails.
struct Denied(std::path::PathBuf);

impl Denied {
    #[cfg(windows)]
    fn set(path: &std::path::Path, deny: bool) {
        let user = std::env::var("USERNAME").unwrap();
        let arguments = if deny {
            ["/deny".to_owned(), format!("{user}:(RD)")]
        } else {
            ["/remove:d".to_owned(), user]
        };
        let result = std::process::Command::new("icacls")
            .arg(path)
            .args(arguments)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }

    #[cfg(unix)]
    fn set(path: &std::path::Path, deny: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if deny { 0o000 } else { 0o755 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// `None` when the right cannot be taken away, as for root.
    fn new(path: std::path::PathBuf) -> Option<Self> {
        Self::set(&path, true);
        let denied = Self(path);
        fs::read_dir(&denied.0).is_err().then_some(denied)
    }
}

impl Drop for Denied {
    fn drop(&mut self) {
        Self::set(&self.0, false);
    }
}

#[test]
fn an_unreadable_root_is_not_reported_as_scanned() {
    let setup = Setup::new();
    setup.write("kept.txt", "x");
    let root = setup.add();
    setup.scan(&root);
    let before = indexed(&setup.engine);
    let Some(denied) = Denied::new(setup.files.clone()) else {
        return;
    };

    let job = setup.scan(&root);
    assert_eq!(job.state, JobState::Failed);
    assert_eq!(setup.reasons(&job)[0].0, "permission_denied");
    assert_eq!(indexed(&setup.engine), before);
    let status = |setup: &Setup| setup.engine.with(|index| index.list_roots()).unwrap()[0].status;
    assert_eq!(status(&setup), RootStatus::Unavailable);

    drop(denied);
    assert_eq!(setup.scan(&root).state, JobState::Completed);
    assert_eq!(status(&setup), RootStatus::Ready);
}

#[test]
fn an_unreadable_folder_keeps_its_entries_and_stops_nothing() {
    let setup = Setup::new();
    setup.write("closed/deep/kept.txt", "x");
    setup.write("closed/also kept.txt", "x");
    setup.write("gone.txt", "x");
    let root = setup.add();
    setup.scan(&root);

    let Some(denied) = Denied::new(setup.files.join("closed")) else {
        return;
    };
    fs::remove_file(setup.files.join("gone.txt")).unwrap();
    setup.write("new.txt", "x");

    let job = setup.scan(&root);
    assert_eq!(job.state, JobState::Completed);
    assert_eq!(
        setup.reasons(&job),
        [("permission_denied".into(), "closed".into())]
    );
    assert_eq!(setup.names(""), ["also kept.txt", "kept.txt", "new.txt"]);

    drop(denied);
    setup.scan(&root);
    assert_eq!(indexed(&setup.engine), on_disk(&setup.files));
}
