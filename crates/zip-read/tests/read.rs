//! ARC-02: reading the documents inside a ZIP.

mod common;

use common::*;
use nearfold_extract_office::{Reason, ZipEntry};
use nearfold_hostile_corpus::{Format, all};
use nearfold_zip_read::{Event, Pick, ReadLimits, ReadReport, by_name, read_documents};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant};

/// What came for one item: its name, its text, and how it ended.
type Item = (String, String, Result<(), Reason>);

fn read_with(
    bytes: &[u8],
    limits: &ReadLimits,
    pick: &dyn Fn(&ZipEntry) -> Pick,
) -> Result<(Vec<Item>, ReadReport), Reason> {
    let mut items: Vec<Item> = Vec::new();
    let mut open = false;
    let report = read_documents(Cursor::new(bytes), limits, &|| false, pick, &mut |event| {
        // `Start` first and `End` last, always.
        assert_eq!(open, !matches!(event, Event::Start { .. }));
        match event {
            Event::Start { entry, .. } => {
                open = true;
                items.push((entry.name.clone(), String::new(), Err(Reason::Internal)));
            }
            Event::Text(part) => items.last_mut().unwrap().1 += part.text,
            Event::Bytes(bytes) => items.last_mut().unwrap().1 += &String::from_utf8_lossy(&bytes),
            Event::End(result) => {
                open = false;
                items.last_mut().unwrap().2 = result.map(|_| ());
            }
        }
    })?;
    assert!(!open);
    assert_eq!(report.read + report.failed, items.len() as u64);
    Ok((items, report))
}

fn read(bytes: &[u8]) -> Result<(Vec<Item>, ReadReport), Reason> {
    read_with(bytes, &ReadLimits::default(), &by_name)
}

#[test]
fn documents_are_read_and_everything_else_is_left_alone() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../extract-office/tests/fixtures");
    let word = std::fs::read(fixtures.join("python.docx")).unwrap();
    let old = std::fs::read(fixtures.join("libreoffice.xls")).unwrap();
    let inner = zip(&[("hidden.txt", b"never read")]);
    let bytes = zip(&[
        ("reports/", b""),
        ("reports/विवरण.txt", "बैठक सोमवार".as_bytes()),
        ("reports/offer.docx", &word),
        ("old.xls", &old),
        ("inner.zip", &inner),
        (".env", b"PASSWORD=1"),
        ("photo.jpg", b"\xff\xd8\xff"),
        ("paper.pdf", b"%PDF-1.7"),
        ("lying.txt", &inner),
        ("last.csv", b"a,b"),
    ]);
    let (items, report) = read(&bytes).unwrap();
    let names: Vec<_> = items.iter().map(|item| item.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "reports/विवरण.txt",
            "reports/offer.docx",
            "old.xls",
            "lying.txt",
            "last.csv"
        ]
    );
    assert_eq!(items[0].1, "बैठक सोमवार");
    assert!(items[1].1.contains("Desk & chair"));
    assert!(!items[2].1.is_empty());
    // A ZIP under another name is not opened either, and costs only itself.
    assert_eq!(items[3].2, Err(Reason::WrongType));
    assert_eq!(items[4].1, "a\tb");
    let expected = ReadReport {
        read: 4,
        failed: 1,
        nested: 1,
        stopped: None,
    };
    assert_eq!(report, expected);
}

#[test]
fn the_caller_can_take_the_bytes_but_never_of_an_archive() {
    let bytes = zip(&[
        ("a/", b""),
        ("a.pdf", b"%PDF-1.7"),
        ("b.zip", b"x"),
        ("c.txt", b"x"),
    ]);
    let (items, _) = read_with(&bytes, &ReadLimits::default(), &|_| Pick::Bytes).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0], ("a.pdf".into(), "%PDF-1.7".into(), Ok(())));
}

#[test]
fn sizes_are_counted_not_believed() {
    let honest = zip(&[("a.txt", &[b'a'; 5000])]);
    for claimed in [10, 9000] {
        let mut lying = honest.clone();
        claim(&mut lying, claimed);
        assert_eq!(
            read(&lying).unwrap().0[0].2,
            Err(Reason::Damaged),
            "{claimed}"
        );
    }
    assert_eq!(read(&honest).unwrap().0[0].2, Ok(()));
}

#[test]
fn limits_for_one_item_and_for_all() {
    let text = [b'a'; 1000];
    let bytes = zip(&[
        ("1.txt", &text),
        ("2.txt", b"small"),
        ("3.txt", &text),
        ("4.txt", &text),
    ]);
    let limits = |change: &dyn Fn(&mut ReadLimits)| {
        let mut limits = ReadLimits::default();
        change(&mut limits);
        read_with(&bytes, &limits, &by_name).unwrap()
    };
    // Too large on its own: only that one is left out.
    let (items, report) = limits(&|limits| limits.item_bytes = 100);
    assert_eq!(items[0].2, Err(Reason::TooLarge));
    assert_eq!(
        (&*items[1].1, report.failed, report.stopped),
        ("small", 3, None)
    );
    // All together: complete up to where it stops.
    let (items, report) = limits(&|limits| limits.unpacked_bytes = 1500);
    assert_eq!((items.len(), report.stopped), (2, Some(Reason::TooLarge)));
    let (items, report) = limits(&|limits| limits.output_bytes = 1002);
    assert_eq!((items.len(), report.stopped), (2, Some(Reason::TooLarge)));
    let (items, report) = limits(&|limits| limits.time = Duration::ZERO);
    assert_eq!((items.len(), report.stopped), (0, Some(Reason::TimedOut)));
}

#[test]
fn cancelling_stops_at_once() {
    let bytes = zip(&[("1.txt", b"a"), ("2.txt", b"b")]);
    let count = std::cell::Cell::new(0);
    let mut started = 0;
    let result = read_documents(
        Cursor::new(&bytes),
        &ReadLimits::default(),
        &|| count.get() > 0,
        &by_name,
        &mut |event| {
            started += u32::from(matches!(event, Event::Start { .. }));
            count.set(1);
        },
    );
    assert_eq!((result, started), (Err(Reason::Cancelled), 1));
}

/// Every hostile file as a ZIP, and every other one inside a ZIP. The good item after it is always read.
#[test]
fn the_whole_corpus_ends_cleanly() {
    let files = all();
    let check = |part: usize| {
        for file in files.iter().skip(part).step_by(4) {
            let started = Instant::now();
            let direct = read(&file.bytes);
            assert_ne!(direct.err(), Some(Reason::Internal), "{file:?}");
            let name = file.path.rsplit('/').next().unwrap();
            let bytes = zip(&[(name, &file.bytes), ("good.txt", b"still here")]);
            let (items, _) = read(&bytes).unwrap();
            assert_eq!(items.last().unwrap().1, "still here", "{file:?}");
            assert!(
                items.iter().all(|item| item.2 != Err(Reason::Internal)),
                "{file:?}"
            );
            assert!(started.elapsed().as_secs() < 30, "{file:?}");
        }
    };
    std::thread::scope(|scope| {
        for part in 0..4 {
            scope.spawn(move || check(part));
        }
    });
}

#[test]
fn hostile_zips_item_by_item() {
    let corpus = all();
    let result = |path: &str| {
        let file = corpus.iter().find(|file| file.path == path).unwrap();
        assert_eq!(file.format, Format::Zip);
        read(&file.bytes)
    };
    let one = |path: &str| result(path).unwrap().0.remove(0).2;
    assert_eq!(one("zip/wrong-checksum.zip"), Err(Reason::Damaged));
    assert_eq!(one("zip/unknown-method.zip"), Err(Reason::Unsupported));
    assert_eq!(one("zip/two-names.zip"), Err(Reason::Damaged));
    assert_eq!(
        one("zip/marked-encrypted.zip"),
        Err(Reason::PasswordProtected)
    );
    assert_eq!(
        result("zip/claims-4-gb.zip").unwrap_err(),
        Reason::SuspiciousCompression
    );
    assert_eq!(result("zip/shared-data.zip").unwrap_err(), Reason::Hostile);
    // Both are read, and neither hides the other.
    let (items, _) = result("zip/same-name-twice.zip").unwrap();
    assert_eq!(items.len(), 2);
    assert_ne!(items[0].1, items[1].1);
    let (items, report) = result("zip/fifty-deep.zip").unwrap();
    assert_eq!((items.len(), report.nested), (0, 1));
    // The text of an item with a dangerous name is harmless: the name is not used as a path.
    assert_eq!(result("zip/path-parent.zip").unwrap().0.len(), 2);
}

/// Made with Python, which writes sizes after the data when it cannot go back in the file.
#[test]
fn a_zip_written_as_a_stream_is_read() {
    let bytes = include_bytes!("fixtures/streamed.zip");
    let (items, _) = read(bytes).unwrap();
    assert_eq!(
        items[0],
        ("notes/चित्र.txt".into(), "streamed text".into(), Ok(()))
    );
}
