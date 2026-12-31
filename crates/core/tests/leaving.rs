//! Files that go into the vault: the original is deleted only while it is the same as the copy, and nothing about
//! it stays in the index.

mod common;

use common::*;
use nearfold_core::{ErrorCode, FileRow, GroupKind};
use std::fs;
use std::path::Path;

fn hash(contents: &str) -> [u8; 32] {
    *blake3::hash(contents.as_bytes()).as_bytes()
}

fn one(setup: &Setup, name: &str) -> FileRow {
    setup.find(name).remove(0)
}

/// The words, in any file of the index: its pages, unused ones too, and its logs.
fn is_written_somewhere(folder: &Path, word: &str) -> bool {
    fs::read_dir(folder).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            return is_written_somewhere(&path, word);
        }
        let bytes = fs::read(&path).unwrap_or_default();
        bytes
            .to_ascii_lowercase()
            .windows(word.len())
            .any(|part| part == word.as_bytes())
    })
}

#[test]
fn nothing_about_a_file_stays_in_the_index() {
    let setup = Setup::new();
    for number in 0..200 {
        setup.write(&format!("Papers/note {number}.txt"), "nothing special");
    }
    let path = setup.write("Papers/Quincedivorce.txt", "the settlement");
    let root = setup.add();
    setup.scan(&root);
    let file = one(&setup, "Quincedivorce");
    let engine = &setup.engine;
    engine
        .with(|index| {
            let group = index.add_group(GroupKind::Tag, "Legal")?;
            index.set_file_groups(file.id, &[group], &[], "ask the zebralawyer")
        })
        .unwrap();
    // A former place too.
    let moved = setup.files.join("Quincedivorce.txt");
    fs::rename(&path, &moved).unwrap();
    setup.scan(&root);
    let data = setup.temp.path().join("data");
    assert!(
        is_written_somewhere(&data, "quincedivorce") && is_written_somewhere(&data, "zebralawyer")
    );

    let file = one(&setup, "Quincedivorce");
    let original = engine.original(file.id).unwrap();
    assert_eq!(
        (original.name.as_str(), original.synced),
        ("Quincedivorce.txt", false)
    );
    assert_eq!(
        std::io::read_to_string(original.open().unwrap()).unwrap(),
        "the settlement"
    );
    engine
        .remove_original(file.id, &hash("the settlement"))
        .unwrap();
    assert!(!moved.exists());
    assert!(setup.find("Quincedivorce").is_empty());
    for word in ["quincedivorce", "zebralawyer"] {
        assert!(!is_written_somewhere(&data, word), "{word}");
    }
    assert_eq!(setup.find("note").len(), 200);
    // The next scan has nothing to say about it.
    let job = setup.scan(&root);
    assert!(setup.reasons(&job).is_empty());
    assert!(engine.original(file.id).is_err());
}

#[test]
fn a_file_that_is_not_the_same_any_more_stays() {
    let setup = Setup::new();
    let path = setup.write("lease.txt", "one");
    let root = setup.add();
    setup.scan(&root);
    let id = one(&setup, "lease").id;
    let engine = &setup.engine;
    let error = engine.remove_original(id, &hash("two")).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotAllowed);
    assert!(path.exists() && setup.find("lease").len() == 1);

    // Another length, another file under the name, and none.
    fs::write(&path, "one more").unwrap();
    assert!(engine.remove_original(id, &hash("one")).is_err());
    assert!(engine.original(id).unwrap().open().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"one more");
    fs::remove_file(&path).unwrap();
    assert_eq!(
        engine.remove_original(id, &hash("one")).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_its_place_is_not_followed() {
    let setup = Setup::new();
    let path = setup.write("lease.txt", "one");
    let root = setup.add();
    setup.scan(&root);
    let id = one(&setup, "lease").id;
    let outside = setup.temp.path().join("outside.txt");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &path).unwrap();
    assert!(setup.engine.remove_original(id, &hash("one")).is_err());
    assert_eq!(fs::read(&outside).unwrap(), b"one");
}
