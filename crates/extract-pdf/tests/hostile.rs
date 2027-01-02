//! Damaged and hostile files, and workers that crash, stall or are stopped.

mod common;

use common::*;
use neofile_extract_pdf::{Failure, Limits, Options, Problem, extract};
use std::fs::{self, File};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn files_that_are_not_pdfs_are_refused() {
    for bytes in [
        &b""[..],
        b"hello",
        b"%PDF-",
        b"%PDF-1.7\n%%EOF",
        b"PK\x03\x04",
    ] {
        let (result, pages) = read_bytes(bytes, &Options::default());
        assert_eq!(
            (result, pages.len()),
            (Err(Failure::NotAPdf), 0),
            "{bytes:?}"
        );
    }
}

#[test]
fn a_worker_or_tesseract_that_is_missing_or_relative_is_refused() {
    let file = File::open(fixture("text.pdf")).unwrap();
    let missing = fixture("no-such-program");
    for worker in [Path::new("neofile-extract-pdf"), &missing] {
        let result = extract(
            worker,
            &file,
            &Options::default(),
            &AtomicBool::new(false),
            |_| panic!("no page can come"),
        );
        assert_eq!(result, Err(Failure::NotAvailable));
    }
}

#[test]
fn a_page_that_uses_too_much_memory_costs_only_itself() {
    let words = [text("One"), text(""), text("Three"), text(""), text("Five")];
    let mut objects = document_objects(&words, &[]);
    // Each pair of bytes stands for 128 spaces, so these pages unpack to 128 MB.
    let bomb = stream("/Filter/RunLengthDecode", &[129, b' '].repeat(1_000_000));
    for page in [1, 3] {
        objects[4 + page * 2] = bomb.clone();
    }
    let options = Options {
        limits: Limits {
            memory_bytes: 64 * 1024 * 1024,
            ..Limits::default()
        },
        ..Options::default()
    };
    let (result, pages) = read_bytes(&pdf(&objects), &options);
    assert_eq!(result, Ok(5));
    let found: Vec<_> = pages
        .iter()
        .map(|page| (page.text.as_str(), page.problem))
        .collect();
    let crashed = ("", Some(Problem::Crashed));
    assert_eq!(
        found,
        [
            ("One", None),
            crashed,
            ("Three", None),
            crashed,
            ("Five", None)
        ]
    );
}

#[test]
fn time_limits_end_the_work() {
    let bytes = document(&[text("One")], &[]);
    let options = Options {
        limits: Limits {
            total_time: Duration::ZERO,
            ..Limits::default()
        },
        ..Options::default()
    };
    assert_eq!(read_bytes(&bytes, &options).0, Err(Failure::TimeLimit));
}

#[test]
fn cancel_stops_between_pages() {
    let pages: Vec<_> = (0..200).map(|_| text("Again")).collect();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("long.pdf");
    fs::write(&path, document(&pages, &[])).unwrap();
    let cancel = AtomicBool::new(false);
    let mut seen = 0;
    let result = extract(
        worker(),
        &File::open(&path).unwrap(),
        &Options::default(),
        &cancel,
        |_| {
            seen += 1;
            cancel.store(true, Ordering::Relaxed);
        },
    );
    assert_eq!((result, seen), (Err(Failure::Cancelled), 1));
}

#[test]
fn nothing_in_a_file_is_run() {
    let folder = tempfile::tempdir().unwrap();
    let marker = folder.path().join("ran");
    let command = marker.to_str().unwrap().replace('\\', "/");
    let action = format!(
        "<</Type/Catalog/Pages 2 0 R/OpenAction<</S/Launch/F(/usr/bin/touch)\
         /Unix<</F(/usr/bin/touch)/P({command})>>/Win<</F(cmd.exe)/P(/c echo x > {command})>>\
         /Next<</S/JavaScript/JS(app.launchURL\\('http://127.0.0.1:9/'\\))>>>>>>"
    );
    let objects = [
        action.into_bytes(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R\
          /Resources<</Font<</F1 5 0 R>>>>>>"
            .to_vec(),
        stream("", b"BT /F1 12 Tf 20 200 Td (Harmless words) Tj ET"),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
    ];
    let (result, pages) = read_bytes(&pdf(&objects), &Options::default());
    assert_eq!(result, Ok(1));
    assert_eq!(pages[0].text, "Harmless words");
    assert!(!marker.exists());
}

/// Whatever a file holds, reading it ends with an answer, and the next file is read as usual.
#[test]
fn hostile_structures_always_end() {
    let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Contents 4 0 R";
    let catalogue = || b"<</Type/Catalog/Pages 2 0 R>>".to_vec();
    let one_page = || b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec();
    let files: Vec<(&str, Vec<Vec<u8>>)> = vec![
        (
            "a page tree that holds itself",
            vec![
                catalogue(),
                b"<</Type/Pages/Kids[2 0 R 2 0 R]/Count 2000000000>>".to_vec(),
            ],
        ),
        (
            "deep nesting",
            vec![
                catalogue(),
                one_page(),
                format!("{page}/X {deep}>>").into(),
                stream("", deep.as_bytes()),
            ],
        ),
        (
            "forms that draw themselves",
            vec![
                catalogue(),
                one_page(),
                format!("{page}/Resources<</XObject<</A 5 0 R>>>>>>").into(),
                stream("", b"/A Do /A Do"),
                stream(
                    "/Type/XObject/Subtype/Form/BBox[0 0 9 9]/Resources<</XObject<</A 5 0 R>>>>",
                    b"/A Do /A Do",
                ),
            ],
        ),
        (
            "an endless page and picture",
            vec![
                catalogue(),
                one_page(),
                b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 1e30 1e30]/Contents 4 0 R\
                  /Resources<</XObject<</A 5 0 R>>>>>>"
                    .to_vec(),
                stream("", b"q 1e30 0 0 1e30 0 0 cm /A Do Q"),
                stream(
                    "/Type/XObject/Subtype/Image/Width 2000000000/Height 2000000000\
                     /ColorSpace/DeviceRGB/BitsPerComponent 16",
                    b"x",
                ),
            ],
        ),
        (
            "a length and a reference to nowhere",
            vec![
                catalogue(),
                one_page(),
                format!("{page}/Resources 99 0 R>>").into(),
                b"<</Length 4 0 R>>\nstream\nBT (x) Tj".to_vec(),
            ],
        ),
    ];
    for (what, objects) in files {
        let started = Instant::now();
        let (result, pages) = read_bytes(&pdf(&objects), &Options::default());
        println!(
            "{what}: {result:?}, {} pages, {:?}",
            pages.len(),
            started.elapsed()
        );
        assert!(started.elapsed() < Duration::from_secs(30), "{what}");
    }
    let (result, _) = read_bytes(&document(&[text("Fine")], &[]), &Options::default());
    assert_eq!(result, Ok(1));
}

/// The text engine passes over what it cannot read, so a lost page could pass for a blank one.
#[test]
fn a_cut_file_never_loses_text_without_saying_so() {
    let whole = fs::read(fixture("text.pdf")).unwrap();
    let (_, good) = read_bytes(&whole, &Options::default());
    let mut reported = 0;
    for part in 1..24 {
        let cut = &whole[..whole.len() * part / 24];
        let (result, pages) = read_bytes(cut, &Options::default());
        for page in &pages {
            let original = &good[page.number as usize - 1];
            let same = page.text == original.text;
            assert!(same || page.problem.is_some(), "part {part}: {page:?}");
            reported += u32::from(!same);
        }
        assert!(result.is_err() || pages.len() == good.len(), "part {part}");
    }
    assert!(reported > 0);
}

#[test]
fn a_page_that_cannot_be_unpacked_is_not_called_blank() {
    let mut objects = document_objects(&[text("Before"), text(""), text("")], &[]);
    objects[6] = stream("/Filter/FlateDecode", &[0xA5; 200]);
    let (result, pages) = read_bytes(&pdf(&objects), &Options::default());
    assert_eq!(result, Ok(3));
    let problems: Vec<_> = pages.iter().map(|page| page.problem).collect();
    // The third page really is blank.
    assert_eq!(problems, [None, Some(Problem::Unreadable), None]);
}

/// Good files with random damage. Repeatable: the same damage each time.
#[test]
fn damaged_files_always_end() {
    let mut random = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |below: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % below as u64) as usize
    };
    let mut files = Vec::new();
    for name in ["text.pdf", "restricted.pdf", "scan.pdf"] {
        let good = fs::read(fixture(name)).unwrap();
        for round in 0..12 {
            let mut bytes = good.clone();
            if round % 3 == 0 {
                bytes.truncate(next(good.len()));
            }
            for _ in 0..next(60) {
                let at = next(bytes.len().max(1));
                if let Some(byte) = bytes.get_mut(at) {
                    *byte = next(256) as u8;
                }
            }
            files.push(bytes);
        }
    }
    thread::scope(|scope| {
        for files in files.chunks(files.len().div_ceil(4)) {
            scope.spawn(move || {
                for bytes in files {
                    let started = Instant::now();
                    let (result, pages) = read_bytes(bytes, &Options::default());
                    if let Ok(count) = result {
                        let numbers: Vec<u32> = pages.iter().map(|page| page.number).collect();
                        assert_eq!(numbers, (1..=count).collect::<Vec<_>>());
                    }
                    assert!(started.elapsed() < Duration::from_secs(60));
                }
            });
        }
    });
}

/// Stand-ins for Tesseract, which need a Unix shell.
#[cfg(unix)]
mod tesseract {
    use super::*;
    use neofile_extract_pdf::Ocr;
    use std::os::unix::fs::PermissionsExt;

    fn options(folder: &Path, script: &str, ocr_time: Duration) -> Options {
        let program = folder.join("tesseract");
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Options {
            picture: false,
            tables: false,
            small_picture: None,
            ocr: Some(Ocr {
                program,
                data: folder.to_owned(),
                temporary: folder.join("temporary"),
                languages: vec!["eng".into()],
            }),
            limits: Limits {
                ocr_time,
                ..Limits::default()
            },
        }
    }

    fn scan_between_texts() -> Vec<u8> {
        let pages = [text("Before"), picture(first_extra(3)), text("After")];
        document(&pages, &[bars(400, 560)])
    }

    #[test]
    fn a_stuck_or_failing_tesseract_costs_only_its_page() {
        let folder = tempfile::tempdir().unwrap();
        let worker = install(folder.path());
        for (script, problem) in [
            ("exec sleep 60", Problem::TimeLimit),
            ("exec sleep 60 >&-", Problem::TimeLimit),
            ("cat > /dev/null; exit 1", Problem::OcrFailed),
            ("kill -9 $$", Problem::OcrFailed),
        ] {
            let options = options(folder.path(), script, Duration::from_secs(1));
            let (result, pages) = read_with(&worker, &file(&scan_between_texts()), &options);
            assert_eq!(result, Ok(3));
            assert_eq!(pages[1].problem, Some(problem), "{script}");
            assert_eq!(pages[2].text, "After");
        }
    }

    #[test]
    fn a_scan_that_cannot_be_decoded_is_not_called_blank() {
        let folder = tempfile::tempdir().unwrap();
        let worker = install(folder.path());
        let options = options(folder.path(), "exit 0", Duration::from_secs(1));
        let broken = stream(
            "/Type/XObject/Subtype/Image/Width 400/Height 560/ColorSpace/DeviceGray\
             /BitsPerComponent 8/Filter/DCTDecode",
            b"not a JPEG",
        );
        let bytes = document(&[picture(first_extra(1))], &[broken]);
        let (result, pages) = read_with(&worker, &file(&bytes), &options);
        assert_eq!(result, Ok(1));
        assert_eq!(pages[0].problem, Some(Problem::Unreadable));
    }

    #[test]
    fn a_tesseract_outside_our_own_folder_is_refused() {
        let ours = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let worker = install(ours.path());
        let mut options = options(other.path(), "exit 0", Duration::from_secs(1));
        let link = ours.path().join("tesseract");
        std::os::unix::fs::symlink(other.path().join("tesseract"), &link).unwrap();
        let outside = options.ocr.as_ref().unwrap().program.clone();
        for program in [outside, link, "tesseract".into()] {
            options.ocr.as_mut().unwrap().program = program;
            let (result, _) = read_with(&worker, &file(&scan_between_texts()), &options);
            assert_eq!(result, Err(Failure::NotAvailable));
        }
    }

    #[test]
    fn cancel_also_stops_tesseract() {
        let folder = tempfile::tempdir().unwrap();
        let note = folder.path().join("pid");
        let script = format!("echo $$ > '{}'; exec sleep 60", note.display());
        let options = options(folder.path(), &script, Duration::from_secs(50));
        let file = file(&scan_between_texts());
        let worker = install(folder.path());
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                while !fs::read_to_string(&note).is_ok_and(|pid| pid.ends_with('\n')) {
                    assert!(started.elapsed() < Duration::from_secs(40));
                    thread::sleep(Duration::from_millis(20));
                }
                cancel.store(true, Ordering::Relaxed);
            });
            extract(&worker, &file, &options, &cancel, |_| {})
        });
        assert_eq!(result, Err(Failure::Cancelled));
        let pid = fs::read_to_string(&note).unwrap();
        let alive = std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .status()
            .unwrap();
        assert!(!alive.success(), "Tesseract is still running");
    }
}

#[test]
fn a_file_that_is_no_picture_is_refused_and_a_broken_one_harms_nothing() {
    let options = Options {
        picture: true,
        tables: false,
        small_picture: None,
        ..Options::default()
    };
    // The other formats are not promised, so a wrong name does not bring them in.
    for bytes in [
        &b"not a picture"[..],
        b"",
        b"GIF89a",
        &document(&[text("A PDF")], &[]),
    ] {
        assert_eq!(read_bytes(bytes, &options).0, Err(Failure::NotAPdf));
    }
    // Nothing is unpacked when there is no OCR.
    let photo = fs::read(fixture("photo.jpg")).unwrap();
    let (result, pages) = read_bytes(&photo, &options);
    assert_eq!(result, Ok(1));
    assert_eq!(pages[0].problem, Some(Problem::NeedsOcr));
}
