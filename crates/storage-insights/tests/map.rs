mod common;

use common::*;
use neofile_storage_insights::map::{Level, Target, space_map};
use neofile_storage_insights::{Category, Error};

fn made_up() -> rusqlite::Connection {
    let index = index();
    root(&index, 1, "/made-up/home");
    folder(&index, 1, 1, None, "");
    folder(&index, 2, 1, Some(1), "films");
    folder(&index, 3, 1, Some(2), "films/old");
    folder(&index, 4, 1, Some(1), "empty");
    file(&index, 1, "note.txt", 10, 1);
    file(&index, 2, "new.mp4", 600, 1);
    file(&index, 3, "old.mkv", 300, 800);
    file(&index, 1, "photo.jpg", 90, 400);
    index
}

#[test]
fn a_folder_counts_everything_below_it() {
    let map = space_map(&made_up(), Level::Folder(1), 100.0, 100.0, 20, NOW).unwrap();
    assert_eq!((map.files, map.bytes), (4, 1000));
    let lines: Vec<_> = map
        .items
        .iter()
        .map(|item| (item.label.as_str(), item.bytes, item.old_bytes, item.target))
        .collect();
    assert_eq!(lines[0], ("films", 900, 300, Target::Folder(2)));
    assert_eq!(lines[1].0, "photo.jpg");
    assert_eq!(lines[1].2, 90);
    assert_eq!(lines[2].0, "note.txt");
    assert_eq!(lines.len(), 3, "an empty folder has no box");
    let area = |i: usize| {
        let rect = map.items[i].rect.unwrap();
        rect.width * rect.height
    };
    // The note is 10 of 1000 bytes, and is drawn as a twenty-fifth: 900 of 1030 are left for the films.
    assert!((area(0) - 10_000.0 * 900.0 / 1030.0).abs() < 1e-6);
}

#[test]
fn types_and_one_type() {
    let index = made_up();
    let map = space_map(&index, Level::Types, 100.0, 100.0, 20, NOW).unwrap();
    assert_eq!(map.items[0].target, Target::Type(Category::Videos));
    assert_eq!((map.items[0].files, map.items[0].bytes), (2, 900));
    assert_eq!(map.bytes, 1000);

    let videos = space_map(&index, Level::Type(Category::Videos), 100.0, 100.0, 20, NOW).unwrap();
    let names: Vec<_> = videos
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect();
    assert_eq!(names, ["new.mp4", "old.mkv"]);
}

#[test]
fn small_things_share_one_box_and_missing_files_do_not_count() {
    let index = made_up();
    index
        .execute("UPDATE files SET missing_ns = 1 WHERE name = 'new.mp4'", [])
        .unwrap();
    let map = space_map(&index, Level::Folder(1), 100.0, 100.0, 2, NOW).unwrap();
    assert_eq!(map.bytes, 400);
    assert_eq!(map.items.len(), 2);
    assert_eq!(map.items[1].target, Target::Rest);
    assert_eq!((map.items[1].files, map.items[1].bytes), (2, 100));
}

#[test]
fn approved_folders_and_a_folder_that_is_gone() {
    let index = made_up();
    root(&index, 2, "/made-up/home/films"); // inside the first: not counted twice
    folder(&index, 9, 2, None, "");
    file(&index, 9, "new.mp4", 600, 1);
    let map = space_map(&index, Level::Folders, 100.0, 100.0, 20, NOW).unwrap();
    assert_eq!(map.items.len(), 1);
    assert_eq!(map.items[0].target, Target::Folder(1));
    assert_eq!(map.bytes, 1000);
    for gone in [9, 77] {
        assert!(matches!(
            space_map(&index, Level::Folder(gone), 100.0, 100.0, 20, NOW),
            Err(Error::NotFound)
        ));
    }
}
