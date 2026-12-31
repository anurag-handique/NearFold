//! Ordinary files: text with page numbers, passwords, and pages that need OCR.

mod common;

use common::*;
use nearfold_extract_pdf::{Failure, Limits, Options, Problem, Source};
use std::fs::{self, File};

#[test]
fn each_text_comes_with_its_page_number() {
    let pages = [text("First lantern"), text("Second lantern"), text("Third")];
    let (result, pages) = read_bytes(&document(&pages, &[]), &Options::default());
    assert_eq!(result, Ok(3));
    let found: Vec<_> = pages
        .iter()
        .map(|page| (page.number, page.text.as_str(), page.source, page.problem))
        .collect();
    assert_eq!(
        found,
        [
            (1, "First lantern", Source::Text, None),
            (2, "Second lantern", Source::Text, None),
            (3, "Third", Source::Text, None),
        ]
    );
}

#[test]
fn english_hindi_and_a_table_are_read_exactly() {
    let path = fixture("text.pdf");
    let before = fs::read(&path).unwrap();
    let (result, pages) = read(&File::open(&path).unwrap(), &Options::default());
    assert_eq!(result, Ok(3));
    assert!(pages[0].text.contains("Payment of 4,250 rupees is due"));
    assert!(
        pages[1]
            .text
            .contains("किरायेदार हर महीने की पहली तारीख को किराया देगा।")
    );
    assert!(pages[2].text.contains("Mooring rope 1,275"));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_password_is_asked_for_only_when_opening_needs_one() {
    let open = |name| read(&File::open(fixture(name)).unwrap(), &Options::default());
    assert_eq!(open("password.pdf").0, Err(Failure::PasswordNeeded));
    let (result, pages) = open("restricted.pdf");
    assert_eq!(result, Ok(1));
    assert_eq!(pages[0].text, "The orchard gate is painted green.");
}

#[test]
fn a_scanned_page_is_reported_when_ocr_is_off() {
    let extra = [bars(400, 560)];
    let pages = [text("Before"), picture(first_extra(3)), text("After")];
    let (result, pages) = read_bytes(&document(&pages, &extra), &Options::default());
    assert_eq!(result, Ok(3));
    assert_eq!(pages[0].text, "Before");
    assert_eq!(pages[1].problem, Some(Problem::NeedsOcr));
    assert_eq!(pages[2].text, "After");
}

#[test]
fn limits_on_size_pages_and_text_are_kept() {
    let bytes = document(&[text("One page"), text("Two pages"), text("Three")], &[]);
    let with = |limits| {
        let options = Options {
            limits,
            ..Options::default()
        };
        read_bytes(&bytes, &options)
    };
    let (result, pages) = with(Limits {
        file_bytes: 100,
        ..Limits::default()
    });
    assert_eq!((result, pages.len()), (Err(Failure::TooLarge), 0));
    let (result, pages) = with(Limits {
        pages: 2,
        ..Limits::default()
    });
    assert_eq!((result, pages.len()), (Err(Failure::TooManyPages), 2));
    let (result, pages) = with(Limits {
        page_text_bytes: 3,
        ..Limits::default()
    });
    assert_eq!(result, Ok(3));
    assert_eq!(pages[0].text, "One");
    assert_eq!(pages[0].problem, Some(Problem::TextLimit));
}
