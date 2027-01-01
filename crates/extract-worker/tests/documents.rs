//! The real worker with real documents: every kind, every limit, cancelling and crashes.

mod common;

use common::*;
use nearfold_extract_worker::protocol::{
    Failure, Item, Kind, Limits, PageProblem, PdfLimits, Place, TablePlace, Task,
};
use nearfold_extract_worker::{Extractor, kind_of};
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Slow enough to be stopped in the middle, on any machine.
fn long_csv() -> File {
    file("a,b,c\n".repeat(5_000_000).as_bytes())
}

/// Memory for ordinary documents but not for [`greedy`].
fn little_memory() -> Limits {
    Limits {
        memory_bytes: 24 << 20,
        ..Limits::default()
    }
}

/// Text in an old encoding needs its size in memory more than once.
fn greedy() -> File {
    file(&b"caf\xe9 ".repeat(2_500_000))
}

#[test]
fn every_kind_is_read_by_one_worker() {
    let mut extractor = extractor(Limits::default());
    assert_eq!(extractor.process_id(), None);
    let mut process = None;
    let mut check = |file: File, name: &str, place: &dyn Fn(&Place) -> bool| {
        let (result, items) = read(&mut extractor, &file, kind_of(name).unwrap());
        let summary = result.unwrap();
        assert_eq!(summary.items, items.len() as u64, "{name}");
        assert!(!summary.truncated, "{name}");
        assert!(!text(&items).is_empty(), "{name}");
        assert!(place(place_of(&items[0])), "{name}: {:?}", items[0]);
        let now = extractor.process_id();
        assert!(
            now.is_some() && *process.get_or_insert(now) == now,
            "{name}"
        );
    };
    check(file(b"one\ntwo"), "a.txt", &|place| {
        *place == Place::Lines { first: 1, last: 2 }
    });
    check(file(b"fn main() {}"), "a.rs", &|place| {
        matches!(place, Place::Lines { .. })
    });
    check(file(b"# Title\nwords"), "a.md", &|place| {
        matches!(place, Place::Heading { .. })
    });
    check(file(b"a,b\n1,2"), "a.CSV", &|place| {
        *place == Place::Row { row: 1 }
    });
    for name in ["libreoffice.docx", "libreoffice.doc", "python.docx"] {
        check(fixture(name), name, &|place| {
            matches!(place, Place::Section { .. } | Place::Note(_))
        });
    }
    for name in ["libreoffice.xlsx", "libreoffice.xls", "python.xlsx"] {
        check(fixture(name), name, &|place| {
            matches!(place, Place::SheetRow { .. })
        });
    }
    for name in ["libreoffice.pptx", "libreoffice.ppt", "python.pptx"] {
        check(fixture(name), name, &|place| {
            matches!(place, Place::Slide { .. })
        });
    }
    check(fixture("text.pdf"), "text.PDF", &|place| {
        matches!(
            place,
            Place::Page {
                number: 1,
                confidence: None,
                problem: None
            }
        )
    });
}

#[test]
fn a_zip_file_is_listed() {
    // An Office file is a ZIP file.
    let mut extractor = extractor(Limits::default());
    let (result, items) = read(&mut extractor, &fixture("python.docx"), Kind::Zip);
    assert_eq!(result.unwrap().items, items.len() as u64);
    assert!(items.iter().any(|item| {
        matches!(item, Item::Entry(entry) if entry.name.0 == "word/document.xml" && entry.size > 0)
    }));
}

#[test]
fn tables_come_with_their_place_and_cells() {
    let mut extractor = extractor(Limits::default());
    let csv = file(b"name,price\nquince,12\npear,9\n");
    let (result, items) = run(&mut extractor, &csv, &Task::Tables(Kind::Csv));
    assert!(!result.unwrap().truncated);
    let [Item::Table(table), Item::Rows(rows)] = &items[..] else {
        panic!("{items:?}");
    };
    assert_eq!(table.place, TablePlace::Rows { first: 1, last: 3 });
    assert_eq!((table.columns, rows.0.len()), (2, 3));
    assert_eq!(rows.0[1], ["quince", "12"]);

    let (result, _) = run(&mut extractor, &csv, &Task::Tables(Kind::Pdf));
    assert_eq!(result, Err(Failure::Damaged));
    let (result, _) = run(&mut extractor, &csv, &Task::Tables(Kind::PowerPoint));
    assert_eq!(result, Err(Failure::Unsupported));
}

fn zip_of(items: &[(&str, &[u8])]) -> File {
    let mut writer = zip::ZipWriter::new(tempfile::tempfile().unwrap());
    for (name, content) in items {
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap()
}

#[test]
fn the_documents_in_a_zip_are_read_and_named() {
    let inside = zip_of(&[
        ("notes/one.txt", b"first words"),
        ("notes/.env", b"password=1"),
        ("broken.docx", b"not a document"),
        ("older.zip", b"PK"),
        ("two.md", b"# Two\nsecond words"),
    ]);
    let mut extractor = extractor(Limits::default());
    let (result, items) = run(&mut extractor, &inside, &Task::ZipDocuments);
    assert_eq!(result.unwrap().incomplete, 1);
    let names: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::Inside(name) => Some(name.0.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["notes/one.txt", "two.md"]);
    let text = text(&items);
    assert!(text.contains("first words") && text.contains("second words"));
    assert!(!text.contains("password"));
}

#[test]
fn chosen_items_of_a_zip_arrive_whole() {
    let large: Vec<u8> = (0..200_000_u32).flat_map(u32::to_le_bytes).collect();
    let packed = zip_of(&[("a.bin", &large), ("b.txt", b"no"), ("c.txt", b"yes")]);
    let mut extractor = extractor(Limits::default());
    let mut task = |bytes| {
        let numbers = vec![0, 2];
        run(&mut extractor, &packed, &Task::ZipItems { numbers, bytes })
    };
    let (result, items) = task(large.len() as u64 + 3);
    assert!(result.is_ok());
    let mut found = [Vec::new(), Vec::new(), Vec::new()];
    let mut ended = Vec::new();
    for item in items {
        match item {
            Item::Bytes { number, bytes } => found[number].extend(bytes.0),
            Item::ItemEnd { number, failure } => ended.push((number, failure)),
            other => panic!("{other:?}"),
        }
    }
    assert!(found[0] == large && found[1].is_empty() && found[2] == b"yes");
    assert_eq!(ended, [(0, None), (2, None)]);
    assert_eq!(task(large.len() as u64).0, Err(Failure::TooLarge));
}

#[test]
fn passwords_and_unknown_files_have_no_reader() {
    for name in [".env", "key.pem", "a.exe", "pdf", ""] {
        assert_eq!(kind_of(name), None, "{name}");
    }
}

#[test]
fn a_document_that_crashes_the_worker_costs_only_itself() {
    let mut extractor = extractor(little_memory());
    let mut processes = Vec::new();
    for _ in 0..3 {
        let (result, items) = read(&mut extractor, &file(b"before"), Kind::Text);
        assert_eq!((result.is_ok(), text(&items).as_str()), (true, "before"));
        processes.push(extractor.process_id().unwrap());

        let (result, _) = read(&mut extractor, &greedy(), Kind::Text);
        assert_eq!(result, Err(Failure::Crashed));
        assert_eq!(extractor.process_id(), None);

        let (result, items) = read(&mut extractor, &file(b"after"), Kind::Text);
        assert_eq!((result.is_ok(), text(&items).as_str()), (true, "after"));
        // Kept for the next round, so there is one new process for each crash.
        processes.push(extractor.process_id().unwrap());
    }
    assert_eq!(processes[1], processes[2]);
    processes.dedup();
    assert_eq!(processes.len(), 4);
}

#[test]
fn a_pdf_page_that_crashes_its_reader_leaves_the_worker_alone() {
    let mut extractor = extractor(Limits {
        pdf: PdfLimits {
            memory_bytes: 64 << 20,
            ..PdfLimits::default()
        },
        ..Limits::default()
    });
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id();
    let (result, items) = read(
        &mut extractor,
        &file(&bomb("Page one", 128 << 20)),
        Kind::Pdf,
    );
    let summary = result.unwrap();
    assert_eq!((summary.items, summary.incomplete), (2, 1));
    assert_eq!(text(&items).trim(), "Page one");
    let crashed = Place::Page {
        number: 2,
        confidence: None,
        problem: Some(PageProblem::Crashed),
    };
    assert_eq!(*place_of(&items[1]), crashed);
    assert_eq!(extractor.process_id(), process);
}

#[test]
fn a_worker_that_was_killed_between_documents_is_replaced_unnoticed() {
    let mut extractor = extractor(Limits::default());
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id().unwrap();
    kill(process);
    let (result, items) = read(&mut extractor, &file(b"still read"), Kind::Text);
    assert!(result.is_ok());
    assert_eq!(text(&items), "still read");
    assert_ne!(extractor.process_id(), Some(process));
}

#[test]
fn damaged_and_hostile_files_do_not_stop_the_rest() {
    let mut extractor = extractor(Limits::default());
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id();
    for (file, kind, expected) in [
        (file(b"not an office file"), Kind::Word, Failure::WrongType),
        (file(b"not a pdf"), Kind::Pdf, Failure::Damaged),
        (file(b"not a zip"), Kind::Zip, Failure::WrongType),
        (file(&[0; 100]), Kind::Text, Failure::NotText),
        (
            fixture("password.pdf"),
            Kind::Pdf,
            Failure::PasswordProtected,
        ),
    ] {
        assert_eq!(read(&mut extractor, &file, kind).0, Err(expected));
        assert_eq!(extractor.process_id(), process);
    }
    let (result, items) = read(&mut extractor, &file(b"fine"), Kind::Text);
    assert_eq!((result.is_ok(), text(&items).as_str()), (true, "fine"));
}

#[test]
fn time_runs_out_for_one_document_only() {
    let mut extractor = extractor(Limits {
        time: Duration::from_millis(100),
        ..Limits::default()
    });
    let started = Instant::now();
    let (result, _) = read(&mut extractor, &long_csv(), Kind::Csv);
    assert_eq!(result, Err(Failure::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(read(&mut extractor, &file(b"x"), Kind::Text).0.is_ok());
}

#[test]
fn text_is_cut_at_the_limit() {
    let mut extractor = extractor(Limits {
        output_bytes: 1000,
        ..Limits::default()
    });
    let (result, items) = read(&mut extractor, &long_csv(), Kind::Csv);
    assert!(result.unwrap().truncated);
    assert!((900..=1000).contains(&text_bytes(&items)));

    let (result, items) = read(
        &mut extractor,
        &file(&bomb(&"word ".repeat(400), 128)),
        Kind::Pdf,
    );
    let summary = result.unwrap();
    assert_eq!((summary.truncated, summary.incomplete), (true, 1));
    assert!((900..=1000).contains(&text_bytes(&items)));
}

#[test]
fn cancelling_stops_soon_and_keeps_the_worker() {
    let mut extractor = extractor(Limits::default());
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id();
    let cancel = AtomicBool::new(false);
    let mut asked = None;
    let result = extractor.extract(&long_csv(), Kind::Csv, &cancel, |_| {
        assert!(asked.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(1)));
        asked.get_or_insert_with(Instant::now);
        cancel.store(true, Ordering::Relaxed);
    });
    assert_eq!(result, Err(Failure::Cancelled));
    assert!(asked.unwrap().elapsed() < Duration::from_secs(3));
    assert_eq!(extractor.process_id(), process);

    // Before it began.
    let result = extractor.extract(&file(b"x"), Kind::Text, &cancel, |_| panic!());
    assert_eq!(result, Err(Failure::Cancelled));
    assert!(read(&mut extractor, &file(b"x"), Kind::Text).0.is_ok());
}

#[test]
fn a_caller_that_panics_gets_a_new_worker() {
    let mut extractor = extractor(Limits::default());
    let never = AtomicBool::new(false);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        extractor.extract(&file(b"x"), Kind::Text, &never, |_| panic!("on purpose"))
    }));
    assert!(result.is_err());
    assert_eq!(extractor.process_id(), None);
    let (result, items) = read(&mut extractor, &file(b"next"), Kind::Text);
    assert_eq!((result.is_ok(), text(&items).as_str()), (true, "next"));
}

#[test]
fn workers_run_side_by_side() {
    thread::scope(|scope| {
        for number in 0..4 {
            scope.spawn(move || {
                let mut extractor = extractor(little_memory());
                for round in 0..5 {
                    let words = format!("worker {number} round {round}");
                    let (result, items) = read(&mut extractor, &file(words.as_bytes()), Kind::Text);
                    assert_eq!((result.is_ok(), text(&items)), (true, words));
                    if number == 0 && round % 2 == 0 {
                        let crash = read(&mut extractor, &greedy(), Kind::Text).0;
                        assert_eq!(crash, Err(Failure::Crashed));
                    }
                }
            });
        }
    });
}

#[test]
fn a_missing_worker_or_reader_is_reported() {
    let folder = folder();
    let missing = folder.path().join(program("nearfold-extract-worker"));
    let mut extractor = Extractor::new(missing.clone(), Limits::default(), None);
    let result = read(&mut extractor, &file(b"x"), Kind::Text).0;
    assert_eq!(result, Err(Failure::NotAvailable));

    let mut extractor = Extractor::new("nearfold-extract-worker".into(), Limits::default(), None);
    let result = read(&mut extractor, &file(b"x"), Kind::Text).0;
    assert_eq!(result, Err(Failure::NotAvailable));

    // Without the PDF reader everything else still works.
    place(&worker(), &missing);
    let mut extractor = Extractor::new(missing, Limits::default(), None);
    let result = read(&mut extractor, &fixture("text.pdf"), Kind::Pdf).0;
    assert_eq!(result, Err(Failure::NotAvailable));
    assert!(read(&mut extractor, &file(b"x"), Kind::Text).0.is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn the_worker_leaves_no_core_dump_and_ends_with_its_extractor() {
    let mut extractor = extractor(Limits::default());
    read(&mut extractor, &file(b"x"), Kind::Text).0.unwrap();
    let process = extractor.process_id().unwrap();
    let limits = std::fs::read_to_string(format!("/proc/{process}/limits")).unwrap();
    let core = limits
        .lines()
        .find(|line| line.starts_with("Max core file size"));
    let words: Vec<_> = core.unwrap().split_whitespace().collect();
    assert_eq!(words[4..6], ["1", "1"]);
    drop(extractor);
    assert!(!std::path::Path::new(&format!("/proc/{process}")).exists());
}

/// PDFs in a ZIP go from memory to their reader. One that crashes it costs only its page, and many are read fast.
#[test]
fn pdfs_in_a_zip_are_read_within_the_limits() {
    use std::io::{Seek, Write};
    let good = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../extract-pdf/tests/fixtures/tables.pdf"),
    )
    .unwrap();
    let packed = |files: &[(String, &[u8])]| {
        let mut zip = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        for (name, bytes) in files {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name.as_str(), options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        let mut file = zip.finish().unwrap();
        file.rewind().unwrap();
        file
    };
    let run = |limits: Limits, file: &File| {
        let mut items = Vec::new();
        let mut extractor = extractor(limits);
        let cancel = AtomicBool::new(false);
        let result = extractor.run(file, &Task::ZipDocuments, &cancel, |item| items.push(item));
        (result, items)
    };
    let small = Limits {
        pdf: PdfLimits {
            memory_bytes: 64 << 20,
            ..PdfLimits::default()
        },
        ..Limits::default()
    };
    let bomb = bomb("Page one", 128 << 20);
    let file = packed(&[
        ("bomb.pdf".into(), &bomb),
        ("cut.pdf".into(), &good[..good.len() / 3]),
        ("after.txt".into(), b"still read"),
    ]);
    let (result, items) = run(small, &file);
    assert!(result.unwrap().incomplete >= 1);
    assert!(text(&items).contains("Page one") && text(&items).contains("still read"));

    let many: Vec<_> = (0..100)
        .map(|at| (format!("{at}.pdf"), &good[..]))
        .collect();
    let file = packed(&many);
    let started = std::time::Instant::now();
    let (result, items) = run(Limits::default(), &file);
    println!("100 PDFs of 5 pages in {:?}", started.elapsed());
    let summary = result.unwrap();
    assert_eq!((summary.truncated, summary.incomplete), (false, 0));
    let inside = items.iter().filter(|item| matches!(item, Item::Inside(_)));
    assert_eq!(inside.count(), 100);

    let short = Limits {
        zip_time: std::time::Duration::from_secs(1),
        ..Limits::default()
    };
    let started = std::time::Instant::now();
    let (result, _) = run(short, &file);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    assert!(result.unwrap().truncated);
}
