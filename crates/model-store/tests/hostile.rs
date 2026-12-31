//! Files that are not what they seem. All of them end in a clean error and leave the store empty.

mod common;

use common::{Desk, Gguf, text};
use nearfold_model_store::Error;

fn examine(bytes: &[u8]) -> Result<(), Error> {
    let desk = Desk::new();
    let result = desk.store().examine(&desk.file("a.gguf", bytes));
    desk.assert_tidy(0);
    result.map(|_| ())
}

fn small() -> Gguf {
    Gguf {
        data: vec![7; 100],
        ..Gguf::licensed()
    }
}

#[test]
fn every_cut_before_the_last_block_is_noticed() {
    let bytes = small().bytes();
    assert_eq!(examine(&bytes), Ok(()));
    let start_of_last = bytes.len() - 100 + 64;
    for length in 4..=start_of_last {
        assert_eq!(
            examine(&bytes[..length]),
            Err(Error::Incomplete),
            "{length}"
        );
    }
    for length in 0..4 {
        assert_eq!(examine(&bytes[..length]), Err(Error::NotAModel));
    }
}

#[test]
fn no_changed_byte_causes_a_panic() {
    let desk = Desk::new();
    let store = desk.store();
    let bytes = small()
        .with(
            "numbers",
            9,
            &[&4_u32.to_le_bytes()[..], &2_u64.to_le_bytes(), &[0; 8]].concat(),
        )
        .bytes();
    for position in 0..bytes.len() - 100 {
        for value in [0, 1, 9, 0x7f, 0xff] {
            let mut bytes = bytes.clone();
            bytes[position] = value;
            let _ = store.examine(&desk.file("a.gguf", &bytes));
        }
    }
}

#[test]
fn other_formats_and_versions_are_refused() {
    for bytes in [&b"PK\x03\x04 a zip file"[..], b"%PDF-1.7", b"gguf", b""] {
        assert_eq!(examine(bytes), Err(Error::NotAModel));
    }
    for version in [0, 1, 4, 3_u32.swap_bytes()] {
        let file = Gguf { version, ..small() };
        assert_eq!(examine(&file.bytes()), Err(Error::Unsupported));
    }
    let empty = Gguf {
        tensors: Vec::new(),
        ..small()
    };
    assert_eq!(examine(&empty.bytes()), Err(Error::Unsupported));
}

#[test]
fn one_part_of_several_is_refused() {
    let part = |count: u16| small().with("split.count", 2, &count.to_le_bytes()).bytes();
    assert_eq!(examine(&part(3)), Err(Error::Unsupported));
    assert_eq!(examine(&part(1)), Ok(()));
}

#[test]
fn impossible_sizes_are_refused_at_once() {
    let huge = u64::MAX.to_le_bytes();
    let array = |kind: u32, count: [u8; 8]| [&kind.to_le_bytes()[..], &count].concat();
    for (kind, value, expected) in [
        (8, huge.to_vec(), Error::Incomplete),
        (9, array(0, huge), Error::Incomplete),
        (9, array(12, huge), Error::Damaged),
        (9, array(8, huge), Error::Incomplete),
        (9, array(9, 1_u64.to_le_bytes()), Error::Damaged),
        (99, Vec::new(), Error::Damaged),
    ] {
        let file = small().with("made.up", kind, &value);
        assert_eq!(examine(&file.bytes()), Err(expected));
    }
    // The numbers of tensors and of entries.
    for position in [8, 16] {
        let mut bytes = small().bytes();
        bytes[position..position + 8].copy_from_slice(&huge);
        assert_eq!(examine(&bytes), Err(Error::Damaged));
    }
    let file = Gguf {
        tensors: vec![u64::MAX],
        ..small()
    };
    assert_eq!(examine(&file.bytes()), Err(Error::Incomplete));
    for alignment in [0_u32, 24] {
        let file = small().with("general.alignment", 4, &alignment.to_le_bytes());
        assert_eq!(examine(&file.bytes()), Err(Error::Damaged));
    }
}

#[test]
fn a_header_that_never_ends_is_refused() {
    // Sparse where the system allows it, so it takes no real space.
    let desk = Desk::new();
    let mut start = small();
    start.tensors = Vec::new();
    start.data = Vec::new();
    let mut bytes = start
        .with(
            "made.up",
            9,
            &[&8_u32.to_le_bytes()[..], &(1_u64 << 40).to_le_bytes()].concat(),
        )
        .bytes();
    bytes[8] = 1; // one tensor, that is never reached
    let path = desk.file("a.gguf", &bytes);
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_len(300 << 20).unwrap();
    assert_eq!(desk.store().examine(&path).unwrap_err(), Error::Damaged);
}

#[test]
fn two_answers_to_one_question_are_refused() {
    let file = small().with_text("general.license", "gpl-3.0");
    assert_eq!(examine(&file.bytes()), Err(Error::Damaged));
}

#[test]
fn a_licence_that_is_not_usable_text_is_unknown() {
    let not_utf8 = [&2_u64.to_le_bytes()[..], &[0xff, 0xfe]].concat();
    for (kind, value) in [
        (8, not_utf8),
        (8, text(&"x".repeat(5000))),
        (8, text(" \n")),
        (4, vec![1, 0, 0, 0]),
    ] {
        let desk = Desk::new();
        let file = Gguf {
            data: vec![7; 100],
            ..Gguf::new()
        }
        .with("general.license", kind, &value);
        let preview = desk
            .store()
            .examine(&desk.file("a.gguf", &file.bytes()))
            .unwrap();
        assert!(preview.licence.is_unknown());
    }
}

#[test]
fn folders_and_missing_files_are_refused() {
    let desk = Desk::new();
    let store = desk.store();
    let folder = desk.folder.path().join("user");
    assert_eq!(store.examine(&folder).unwrap_err(), Error::NotAFile);
    let missing = folder.join("missing.gguf");
    assert_eq!(store.examine(&missing).unwrap_err(), Error::NotFound);
}

#[cfg(unix)]
#[test]
fn links_and_pipes_are_refused() {
    let desk = Desk::new();
    let store = desk.store();
    let original = desk.file("a.gguf", &small().bytes());
    let link = desk.folder.path().join("link.gguf");
    std::os::unix::fs::symlink(original, &link).unwrap();
    assert_eq!(store.examine(&link).unwrap_err(), Error::Link);

    let pipe = desk.folder.path().join("pipe.gguf");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    assert_eq!(store.examine(&pipe).unwrap_err(), Error::NotAFile);
}
