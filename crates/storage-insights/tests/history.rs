mod common;

use common::*;
use nearfold_storage_insights::history::History;
use nearfold_storage_insights::{Category, Error};

#[test]
fn completed_scans_are_measured_once_and_compared() {
    let temp = tempfile::tempdir().unwrap();
    let mut history = History::open(&temp.path().join("history.db")).unwrap();
    let index = index();
    root(&index, 1, "/made-up/one");
    folder(&index, 1, 1, None, "");
    scanned(&index, 1, NOW - 60 * DAY, "completed");
    file(&index, 1, "a.pdf", 100, 90);

    assert_eq!(history.record(&index).unwrap(), 1);
    assert_eq!(history.record(&index).unwrap(), 0, "the same scan again");

    file(&index, 1, "b.mp4", 500, 10);
    scanned(&index, 1, NOW - 10 * DAY, "cancelled");
    assert_eq!(history.record(&index).unwrap(), 0, "a part is not measured");

    scanned(&index, 1, NOW, "completed");
    assert_eq!(history.record(&index).unwrap(), 1);

    let all = history.measurements("/made-up/one").unwrap();
    assert_eq!(all.iter().map(|m| m.bytes).collect::<Vec<_>>(), [100, 600]);
    let change = history
        .change_since("/made-up/one", NOW - 30 * DAY)
        .unwrap()
        .unwrap();
    assert_eq!((change.files, change.bytes), (1, 500));
    assert_eq!(change.by_type[&Category::Videos], 500);
    assert_eq!(change.by_type[&Category::Documents], 0);
    assert_eq!(change.from_ns, NOW - 60 * DAY);
}

#[test]
fn a_month_that_leaves_a_folder_out_says_so() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("history.db");
    let mut history = History::open(&path).unwrap();
    let index = index();
    for (id, name) in [(1, "/made-up/one"), (2, "/made-up/two")] {
        root(&index, id, name);
        folder(&index, id, id, None, "");
        file(&index, id, "a.bin", 100 * id, 1);
        scanned(&index, id, NOW - 90 * DAY, "completed");
    }
    history.record(&index).unwrap();
    scanned(&index, 1, NOW, "completed");
    history.record(&index).unwrap();

    let months = history.by_month().unwrap();
    assert_eq!(months.len(), 2, "months without a scan are not filled in");
    assert_eq!((months[0].bytes, months[0].folders_measured), (300, 2));
    assert_eq!((months[1].bytes, months[1].folders_measured), (100, 1));
    assert_eq!(months[1].folders_known, 2);

    // A folder that is no longer approved leaves the history too, also after opening again.
    index
        .execute("DELETE FROM scan_roots WHERE id = 2", [])
        .unwrap();
    drop(history);
    let mut history = History::open(&path).unwrap();
    history.record(&index).unwrap();
    assert_eq!(history.folders().unwrap(), ["/made-up/one"]);
    assert!(history.change_since("/made-up/two", 0).unwrap().is_none());
    history.clear().unwrap();
    assert!(history.by_month().unwrap().is_empty());
}

#[test]
fn a_newer_history_is_left_alone() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("history.db");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 9")
        .unwrap();
    assert!(matches!(History::open(&path), Err(Error::NewerHistory)));
}
