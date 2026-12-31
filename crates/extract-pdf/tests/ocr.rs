//! OCR with the real Tesseract. Left out of ordinary runs, because it has to be installed first:
//!
//! `NEARFOLD_TESSERACT=<program> NEARFOLD_TESSDATA=<folder with eng, hin and osd>
//! cargo test -p nearfold-extract-pdf --test ocr -- --ignored`

mod common;

use common::*;
use nearfold_extract_pdf::{Ocr, Options, Page, Source};
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Copies Tesseract into the worker's folder, as an installer would.
fn options(folder: &Path) -> Options {
    let path = |name| PathBuf::from(env::var_os(name).unwrap_or_else(|| panic!("set {name}")));
    let source = path("NEARFOLD_TESSERACT");
    let program = folder.join(source.file_name().unwrap());
    fs::copy(&source, &program).unwrap();
    Options {
        ocr: Some(Ocr {
            program,
            data: path("NEARFOLD_TESSDATA"),
            temporary: folder.join("temporary"),
            languages: vec!["eng".into(), "hin".into()],
        }),
        ..Options::default()
    }
}

fn confidence(page: &Page) -> f32 {
    match page.source {
        Source::Ocr { confidence } => confidence,
        Source::Text => panic!("page {} was not read by OCR", page.number),
    }
}

#[test]
#[ignore = "needs Tesseract"]
fn clean_hindi_noisy_and_sideways_scans_are_read() {
    let file = File::open(fixture("scan.pdf")).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let worker = install(folder.path());
    let (result, pages) = read_with(&worker, &file, &options(folder.path()));
    let left = fs::read_dir(folder.path().join("temporary")).unwrap();
    assert_eq!(left.count(), 0);
    assert_eq!(result, Ok(4));
    for page in &pages {
        assert_eq!(page.problem, None);
        assert!(confidence(page) > 80.0, "page {}", page.number);
        let expected = if page.number == 2 {
            "किरायेदार हर महीने की पहली तारीख को किराया देगा।"
        } else {
            "Payment of 4,250 rupees is due on the first"
        };
        assert!(page.text.contains(expected), "page {}", page.number);
    }
}

#[test]
#[ignore = "needs Tesseract"]
fn stored_text_blank_and_wordless_pages_are_told_apart() {
    let blank = stream(
        "/Type/XObject/Subtype/Image/Width 1/Height 1/ColorSpace/DeviceGray/BitsPerComponent 8",
        &[255],
    );
    let first = first_extra(3);
    let pages = [text("Stored words"), picture(first), picture(first + 1)];
    let bytes = document(&pages, &[blank, bars(400, 560)]);
    let folder = tempfile::tempdir().unwrap();
    let worker = install(folder.path());
    let (result, pages) = read_with(&worker, &file(&bytes), &options(folder.path()));
    assert_eq!(result, Ok(3));
    assert_eq!(pages[0].source, Source::Text);
    assert_eq!(pages[0].text, "Stored words");
    assert_eq!((pages[1].text.as_str(), pages[1].problem), ("", None));
    assert_eq!(pages[2].problem, None);
    assert!(confidence(&pages[2]) < 80.0);
}

#[test]
#[ignore = "needs Tesseract"]
fn photos_are_read_the_right_way_up_and_pictures_without_text_give_none() {
    let folder = tempfile::tempdir().unwrap();
    let worker = install(folder.path());
    let options = Options {
        picture: true,
        ..options(folder.path())
    };
    let read = |file: &File| {
        let (result, mut pages) = read_with(&worker, file, &options);
        assert_eq!((result, pages.len()), (Ok(1), 1));
        pages.remove(0)
    };
    // One was taken with the phone on its side, in uneven light. The other has light letters on dark.
    for (name, words) in [
        ("photo.jpg", "Invoice 0412, 14 March 2026"),
        (
            "screen.png",
            "For 250 brochures, folded, on recycled paper.",
        ),
    ] {
        let page = read(&File::open(fixture(name)).unwrap());
        assert!(confidence(&page) > 80.0, "{name}");
        assert!(page.text.contains(words), "{name}");
        assert_eq!(page.problem, None);
    }
    // Leaves, more or less.
    let mut seed = 7_u32;
    let leaves = image::GrayImage::from_fn(900, 700, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        image::Luma([(seed >> 24) as u8])
    });
    let leaves = image::imageops::blur(&leaves, 3.0);
    let mut bytes = std::io::Cursor::new(Vec::new());
    leaves
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let page = read(&file(bytes.get_ref()));
    assert_eq!((page.text.as_str(), page.problem), ("", None));
}
