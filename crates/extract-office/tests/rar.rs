//! ARC-04: listing RAR files. The real files come from another project, see fixtures/rar/LICENSE.txt.

use nearfold_extract_office::{Limits, Reason, ZipListing, list_rar};
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

fn list(bytes: &[u8]) -> Result<ZipListing, Reason> {
    list_rar(Cursor::new(bytes), &Limits::default(), &|| false)
}

fn real(name: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/rar")
            .join(name),
    )
    .unwrap()
}

/// A number the way RAR 5 writes it.
fn number(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    while value > 0x7f {
        bytes.push(value as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
    bytes
}

fn header(body: &[u8]) -> Vec<u8> {
    let mut counted = number(body.len() as u64);
    counted.extend(body);
    let mut bytes = crc32fast::hash(&counted).to_le_bytes().to_vec();
    bytes.extend(counted);
    bytes
}

/// A RAR 5 file whose items claim this name, size and packed size, with as many packed bytes as `there`.
fn five(items: &[(&str, u64, u64, usize)]) -> Vec<u8> {
    let mut bytes = b"Rar!\x1a\x07\x01\x00".to_vec();
    bytes.extend(header(&[1, 0, 0]));
    for (name, size, packed, there) in items {
        let mut body = vec![2, 2];
        body.extend(number(*packed));
        body.push(0);
        body.extend(number(*size));
        body.extend([0, 0, 0]);
        body.extend(number(name.len() as u64));
        body.extend(name.as_bytes());
        bytes.extend(header(&body));
        bytes.resize(bytes.len() + there, 7);
    }
    bytes.extend(header(&[5, 0, 0]));
    bytes
}

#[test]
fn both_formats_show_names_sizes_dates_and_folders() {
    for (file, time, utc) in [
        ("rar3-subdirs.rar", (2020, 21), false),
        ("rar5-subdirs.rar", (2020, 18), true),
    ] {
        let listing = list(&real(file)).unwrap();
        assert!(!listing.partial);
        let found = |name: &str| {
            listing
                .entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{file}: {name}"))
        };
        let text = found("sub/with space/long fn.txt");
        assert_eq!((text.size, text.folder, text.utc), (8, false, utc));
        let modified = text.modified.unwrap();
        assert_eq!((modified.year, modified.hour), time);
        assert!(found("sub/üȵĩöḋè").folder);
        assert!(listing.entries.iter().all(|entry| !entry.unsafe_name));
    }
    let old = list(&real("rar15-comment.rar")).unwrap();
    assert_eq!(old.entries[1].name, "FILE2.TXT");
    assert_eq!(list(&real("unicode.rar")).unwrap().entries.len(), 2);
}

#[test]
fn passwords_links_and_parts_are_said() {
    for file in ["rar3-comment-hpsw.rar", "rar5-hpsw.rar"] {
        assert_eq!(list(&real(file)), Err(Reason::PasswordProtected), "{file}");
    }
    for file in ["rar3-comment-psw.rar", "rar5-psw.rar"] {
        let listing = list(&real(file)).unwrap();
        assert!(listing.entries.iter().all(|entry| entry.encrypted));
    }
    for file in ["rar3-symlink-unix.rar", "rar5-evil-symlink-traversal.rar"] {
        let listing = list(&real(file)).unwrap();
        assert!(listing.entries.iter().any(|entry| entry.link), "{file}");
    }
    assert!(list(&real("rar3-vols.part3.rar")).unwrap().partial);
}

#[test]
fn hostile_names_and_sizes_are_marked_or_refused() {
    let listing = list(&five(&[
        ("../../out.txt", 1, 1, 1),
        ("C:\\Windows\\a.txt", 1, 1, 1),
        ("inner.zip", 1, 1, 1),
        ("fine.txt", 1, 1, 1),
    ]))
    .unwrap();
    let marks: Vec<_> = listing
        .entries
        .iter()
        .map(|entry| (entry.unsafe_name, entry.nested))
        .collect();
    assert_eq!(
        marks,
        [(true, false), (true, false), (false, true), (false, false)]
    );
    let bomb = five(&[("zeros.bin", 1 << 40, 100, 100)]);
    assert_eq!(list(&bomb), Err(Reason::SuspiciousCompression));
    for packed in [101, u64::MAX, 1 << 63] {
        let beyond = five(&[("a.txt", 1, packed, 100)]);
        assert_eq!(list(&beyond), Err(Reason::Damaged));
    }
    assert_eq!(list(b"PK\x03\x04 not a RAR"), Err(Reason::WrongType));
    assert_eq!(list(b""), Err(Reason::WrongType));
    assert_eq!(list(b"RE~^ and more"), Err(Reason::Unsupported));
    assert_eq!(list(b"Rar!\x1a\x07\x02\x00..."), Err(Reason::Unsupported));
}

#[test]
fn damaged_files_end_cleanly_wherever_the_damage_is() {
    for file in ["rar3-subdirs.rar", "rar5-subdirs.rar", "unicode.rar"] {
        let whole = real(file);
        for at in 0..whole.len() {
            let cut = list(&whole[..at]);
            // An old one has no mark at its end, so one that ends between two files looks whole.
            assert!(cut.is_err() || file != "rar5-subdirs.rar", "{file} {at}");
            for value in [0, 0xff, whole[at] ^ 0x80] {
                let mut changed = whole.clone();
                changed[at] = value;
                assert_ne!(list(&changed), Err(Reason::Internal), "{file} {at} {value}");
            }
        }
    }
}

#[test]
fn very_many_items_are_listed_fast_and_too_many_are_refused() {
    let names: Vec<String> = (0..100_001).map(|at| format!("f/{at}.txt")).collect();
    let items: Vec<_> = names.iter().map(|name| (name.as_str(), 9, 9, 9)).collect();
    let most = five(&items[..100_000]);
    let started = Instant::now();
    assert_eq!(list(&most).unwrap().entries.len(), 100_000);
    println!("100,000 items in {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(list(&five(&items)), Err(Reason::TooManyEntries));
    let cancelled = list_rar(Cursor::new(&most), &Limits::default(), &|| true);
    assert_eq!(cancelled, Err(Reason::Cancelled));
}
