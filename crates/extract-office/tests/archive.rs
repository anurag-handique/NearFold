//! ARC-01: listing ZIP files.

mod common;

use nearfold_extract_office::{Limits, Modified, Reason, ZipListing, list_zip};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

fn list(bytes: &[u8]) -> Result<ZipListing, Reason> {
    list_zip(Cursor::new(bytes), &Limits::default(), &|| false)
}

/// Overwrites `length` bytes at `offset` after each central directory signature.
fn patch(bytes: &mut [u8], offset: usize, value: &[u8]) {
    let mut at = 0;
    while let Some(found) = bytes[at..].windows(4).position(|w| w == b"PK\x01\x02") {
        let start = at + found + offset;
        bytes[start..start + value.len()].copy_from_slice(value);
        at += found + 4;
    }
}

#[test]
fn names_sizes_dates_and_nested_archives() {
    let time = DateTime::from_date_and_time(2025, 2, 12, 9, 30, 0).unwrap();
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(time);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer.add_directory("2024-trip/", options).unwrap();
    writer.start_file("2024-trip/चित्र.txt", options).unwrap();
    writer.write_all(&[b'a'; 5000]).unwrap();
    writer.start_file("older.ZIP", options).unwrap();
    writer.write_all(b"not even a real archive").unwrap();
    let listing = list(&writer.finish().unwrap().into_inner()).unwrap();

    let [folder, text, nested] = &listing.entries[..] else {
        panic!("{listing:?}")
    };
    assert!(folder.folder && !folder.nested);
    assert_eq!(text.name, "2024-trip/चित्र.txt");
    assert_eq!(text.size, 5000);
    assert!(text.packed < 100 && !text.nested && !text.encrypted && !text.unsafe_name);
    let modified = Modified {
        year: 2025,
        month: 2,
        day: 12,
        hour: 9,
        minute: 30,
        second: 0,
    };
    assert_eq!(text.modified, Some(modified));
    // Marked, listed and never opened: its content is not an archive at all.
    assert!(nested.nested);
    assert_eq!(listing.size, 5023);
}

#[test]
fn contents_are_never_unpacked() {
    let mut bytes = common::zip(&[("a.txt", &[b'a'; 5000])]);
    let data = 30 + "a.txt".len();
    bytes[data..data + 4].fill(0xff);
    // Unpacking this would fail; listing it does not touch it.
    assert_eq!(list(&bytes).unwrap().entries.len(), 1);
}

#[test]
fn dangerous_names_are_marked() {
    for name in [
        "../../evil.txt",
        "/etc/passwd",
        "C:/evil.txt",
        "a\\..\\b.txt",
        "bad\nname",
        "C:evil.txt",
        "notes.txt:hidden",
        "folder:hidden/notes.txt",
        "notes.txt::$DATA",
        "CON.txt",
        "a/nul",
        "aux/notes.txt",
        "Com1.tar.gz",
        "LPT\u{b9}.txt",
        "CON .txt",
        "conin$",
        "notes.txt.",
        "folder /notes.txt",
        "what?.txt",
        "..",
        "../",
        "NUL/",
    ] {
        // The writer cleans names up, so a harmless one of the same length is replaced afterwards.
        let harmless = "x".repeat(name.len());
        let mut bytes = common::zip(&[(&harmless, b"x")]);
        patch(&mut bytes, 46, name.as_bytes());
        let listing = list(&bytes).unwrap();
        assert!(listing.entries[0].unsafe_name, "{name}");
    }
    for name in [
        "notes..txt",
        "a/b.txt",
        "a/b/",
        "./a.txt",
        ".gitignore",
        "CONTRACT.txt",
        "console.txt",
        "notes.con",
        "COM.txt",
        "COM10.txt",
        "common/lpt.txt",
        "\u{928}\u{94b}\u{91f}.txt",
    ] {
        let harmless = "x".repeat(name.len());
        let mut bytes = common::zip(&[(&harmless, b"x")]);
        patch(&mut bytes, 46, name.as_bytes());
        let listing = list(&bytes).unwrap();
        assert!(!listing.entries[0].unsafe_name, "{name}");
    }
}

#[test]
fn hostile_archives_are_refused() {
    // Both items claim the same packed bytes, as the densest zip bombs do.
    let mut shared = common::zip(&[("a.txt", b"same"), ("b.txt", b"same")]);
    patch(&mut shared, 42, &0_u32.to_le_bytes());
    assert_eq!(list(&shared).unwrap_err(), Reason::Hostile);

    // Claims to unpack to almost 4 GB.
    let mut bomb = common::zip(&[("a.txt", b"small")]);
    patch(&mut bomb, 24, &0xffff_fff0_u32.to_le_bytes());
    assert_eq!(list(&bomb).unwrap_err(), Reason::SuspiciousCompression);

    // Claims more packed bytes than the file has.
    let mut long = common::zip(&[("a.txt", b"small")]);
    patch(&mut long, 20, &1_000_000_u32.to_le_bytes());
    assert_eq!(list(&long).unwrap_err(), Reason::Damaged);
}

#[test]
fn too_many_items_are_refused() {
    let items = [("a", &b""[..]), ("b", b""), ("c", b"")];
    let limits = Limits {
        zip_entries: 2,
        ..Limits::default()
    };
    let result = list_zip(Cursor::new(common::zip(&items)), &limits, &|| false);
    assert_eq!(result.unwrap_err(), Reason::TooManyEntries);
}

#[test]
fn damaged_archives_are_refused() {
    let whole = common::zip(&[("a.txt", b"a"), ("b.txt", b"b")]);
    for length in 0..whole.len() {
        assert!(list(&whole[..length]).is_err(), "{length}");
    }
    assert_eq!(list(b"plain text").unwrap_err(), Reason::WrongType);
}
