mod common;

use common::*;
use nearfold_storage_insights::cleanup::{Kind, PAGE, preview, suggestions};

#[test]
fn downloads_copies_archives_and_backups() {
    let index = index();
    root(&index, 1, "/made-up/home");
    folder(&index, 1, 1, None, "");
    folder(&index, 2, 1, Some(1), "Downloads");
    folder(&index, 3, 1, Some(1), "projects");
    folder(&index, 4, 1, Some(3), "projects/quiet");
    folder(&index, 5, 1, Some(4), "projects/quiet/deep");
    folder(&index, 6, 1, Some(3), "projects/busy");
    root(&index, 2, "/made-up/backup");
    folder(&index, 7, 2, None, "");

    file(&index, 2, "old-setup.zip", 7 * MB, 100);
    file(&index, 2, "fresh.zip", 9 * MB, 5);
    file(&index, 4, "a.psd", 60 * MB, 900);
    file(&index, 5, "b.psd", 70 * MB, 800);
    file(&index, 6, "c.psd", 200 * MB, 10);
    let first = file(&index, 1, "photo.jpg", 3 * MB, 40);
    let second = file(&index, 3, "photo copy.jpg", 3 * MB, 40);
    let backed_up = file(&index, 7, "photo.jpg", 3 * MB, 40);
    for copy in [first, second, backed_up] {
        hashed(&index, copy, 7);
    }
    // The same size on the other drive, and never compared: nothing is claimed about either.
    file(&index, 1, "maybe.bin", 5 * MB, 1);
    file(&index, 7, "other.bin", 5 * MB, 1);

    let found = suggestions(&index, NOW).unwrap();
    let get = |kind| found.iter().find(|suggestion| suggestion.kind == kind);
    let downloads = get(Kind::Downloads).unwrap();
    assert_eq!((downloads.files, downloads.bytes), (1, 7 * MB));
    let copies = get(Kind::ExtraCopies).unwrap();
    assert_eq!((copies.files, copies.bytes), (2, 6 * MB));

    let archive = preview(&index, Kind::Archive, 0, NOW).unwrap();
    assert_eq!(archive.entries.len(), 1, "the highest quiet folder only");
    assert_eq!(archive.entries[0].id, 4);
    assert_eq!(archive.entries[0].bytes, 130 * MB);

    let alone = preview(&index, Kind::Backup(1), 0, NOW).unwrap();
    let names: Vec<_> = alone.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["c.psd", "b.psd", "a.psd", "fresh.zip", "old-setup.zip"]
    );

    for suggestion in &found {
        let words = format!("{} {}", suggestion.title, suggestion.reason).to_lowercase();
        assert!(
            !words.contains("safe") && !words.contains("delete"),
            "{words}"
        );
    }
}

#[test]
fn nothing_to_suggest() {
    let index = index();
    assert!(suggestions(&index, NOW).unwrap().is_empty());
    root(&index, 1, "/made-up/Downloads");
    folder(&index, 1, 1, None, "");
    file(&index, 1, "today.txt", 10, 0);
    assert!(suggestions(&index, NOW).unwrap().is_empty());
}

#[test]
fn long_lists_come_in_pages() {
    let index = index();
    root(&index, 1, "/made-up/Downloads");
    folder(&index, 1, 1, None, "");
    for number in 0..PAGE + 3 {
        file(&index, 1, &format!("{number}.txt"), 10, 200);
    }
    let first = preview(&index, Kind::Downloads, 0, NOW).unwrap();
    assert_eq!((first.entries.len(), first.next), (PAGE, Some(PAGE)));
    let last = preview(&index, Kind::Downloads, PAGE, NOW).unwrap();
    assert_eq!((last.entries.len(), last.next), (3, None));
}
