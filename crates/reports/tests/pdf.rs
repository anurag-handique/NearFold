//! Reports as PDF, read back with the PDF reader of the app.

use nearfold_reports::{
    Format, Note, Report, ReportFile, Source, SourcedPoint, render, unprintable,
};
use pdf_oxide::PdfDocument;
use std::time::Instant;

fn pages(report: &Report) -> Vec<String> {
    let bytes = render(report, Format::Pdf).unwrap();
    if let Ok(folder) = std::env::var("NEARFOLD_KEEP_PDF") {
        let name = std::thread::current().name().unwrap().replace("::", "-");
        std::fs::write(format!("{folder}/{name}.pdf"), &bytes).unwrap();
    }
    let document = PdfDocument::from_bytes(bytes).unwrap();
    (0..document.page_count().unwrap())
        .map(|page| document.extract_text(page).unwrap())
        .collect()
}

fn file(name: &str, folder: &str) -> ReportFile {
    ReportFile {
        name: name.into(),
        folder: folder.into(),
        bytes: 2048,
        modified_ns: Some(0),
    }
}

fn report() -> Report {
    Report {
        title: "Office move – कार्यालय बदलना".into(),
        made_ns: 0,
        points: vec![SourcedPoint {
            text: "किराये की सूचना दो महीने पहले देनी है। Notice is two months.".into(),
            sources: vec![1],
        }],
        sources: vec![Source {
            passage: 7,
            file: "किराया अनुबंध.pdf".into(),
            folder: "/home/someone/Documents".into(),
            place: "page 3".into(),
            quote: "मकान मालिक को दो महीने पहले लिखित सूचना दी जाएगी। The notice period is two months, and it is given in writing to the person who owns the house.".into(),
        }],
        files: Some(vec![
            file("किराया अनुबंध.pdf", "/home/someone/Documents"),
            file("costs.xlsx", "/home/someone/Documents/Office move/Money"),
        ]),
        notes: vec![Note {
            file: "costs.xlsx".into(),
            text: "Ask about\nthe deposit".into(),
        }],
        left_out: 1,
    }
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect()
}

#[test]
fn hindi_and_english_with_their_sources() {
    let report = report();
    assert_eq!(unprintable(&report, Format::Pdf), 0);
    let pages = pages(&report);
    assert_eq!(pages.len(), 1);
    let text = squeezed(&pages[0]);
    for expected in [
        "Office move",
        "Notice is two months. [1]",
        "costs.xlsx",
        "page 3",
        "2.0 KB",
        "the deposit",
        "no longer in the index: 1.",
        "Page 1",
        "दो",
    ] {
        assert!(
            text.contains(&squeezed(expected)),
            "{expected}\n{}",
            pages[0]
        );
    }
}

#[test]
fn letters_that_no_font_has_are_counted_and_do_no_harm() {
    let mut report = report();
    report.title = "漢字 ❤\u{fe0f} مرحبا".into();
    assert_eq!(unprintable(&report, Format::Pdf), 8);
    assert_eq!(unprintable(&report, Format::Word), 0);
    assert_eq!(pages(&report).len(), 1);
}

#[test]
fn odd_text_is_kept_inside_the_page() {
    let mut report = report();
    let path = format!("/{}", "पथa".repeat(8_000));
    report.title = String::new();
    report.files = Some(vec![
        file("", ""),
        file(&"n".repeat(255), &path),
        file(
            "\u{202e}fdp.exe\u{0}\r\n\t",
            "\u{94d}\u{93f}\u{200d}\u{300}",
        ),
        file("after.txt", "/"),
    ]);
    report.notes[0].text = "line\n\n\n".repeat(200);
    let pages = pages(&report);
    // The long path goes on over several pages, each with the head of the table.
    assert!(pages.len() > 5, "{}", pages.len());
    assert!(pages[2].contains("Changed"), "{}", pages[2]);
    assert!(pages.iter().any(|page| page.contains("after.txt")));
}

#[test]
fn an_empty_report_is_a_page() {
    let mut report = report();
    report.points.clear();
    report.sources.clear();
    report.notes.clear();
    report.files = Some(Vec::new());
    assert!(pages(&report)[0].contains("No files."));
}

#[test]
fn many_files() {
    let mut report = report();
    report.files = Some(
        (0..5_000)
            .map(|n| {
                file(
                    &format!("चित्र {n} holiday.jpg"),
                    "/home/someone/Pictures/2024/Trips",
                )
            })
            .collect(),
    );
    let started = Instant::now();
    let bytes = render(&report, Format::Pdf).unwrap();
    let took = started.elapsed();
    println!("5,000 files: {took:?}, {} KB", bytes.len() / 1024);
    let document = PdfDocument::from_bytes(bytes).unwrap();
    let last = document.page_count().unwrap() - 1;
    assert!(last > 100);
    assert!(document.extract_text(last).unwrap().contains("the deposit"));
    // Generous: test builds are slow.
    assert!(took.as_secs() < 60, "{took:?}");
}
