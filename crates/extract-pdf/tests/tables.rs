//! DOC-08: tables in PDFs, and saying when one cannot be trusted.

mod common;

use common::*;
use nearfold_extract_pdf::{Doubt, Failure, FoundTable, Limits, Options, Problem};
use std::fs::File;
use std::time::{Duration, Instant};

fn tables() -> Options {
    Options {
        tables: true,
        ..Options::default()
    }
}

fn cells(table: &FoundTable) -> Vec<Vec<&str>> {
    table
        .rows
        .iter()
        .map(|row| row.iter().map(String::as_str).collect())
        .collect()
}

const ROPE: [[&str; 4]; 5] = [
    ["Item", "Qty", "Unit price", "Total"],
    ["Mooring rope", "3", "425.00", "1,275.00"],
    ["Brass lantern", "12", "1,199.50", "14,394.00"],
    ["Canvas sail, white", "1", "8,750.00", "8,750.00"],
    ["Tar (5 litres)", "2", "310.00", "620.00"],
];

#[test]
fn drawn_tables_are_exact_and_guessed_columns_are_said() {
    let (result, pages) = read(&File::open(fixture("tables.pdf")).unwrap(), &tables());
    assert_eq!(result, Ok(5));
    assert!(
        pages
            .iter()
            .all(|page| page.text.is_empty() && page.problem.is_none())
    );

    let [rope, hindi] = &pages[0].tables[..] else {
        panic!("{:?}", pages[0])
    };
    assert_eq!(
        (cells(rope), rope.doubt),
        (ROPE.map(|row| row.to_vec()).to_vec(), None)
    );
    assert_eq!(hindi.rows[1], ["सीता देवी", "पुणे", "₹ 18,500"]);
    assert_eq!(hindi.doubt, None);

    // The same table without any lines.
    let [plain] = &pages[1].tables[..] else {
        panic!("{:?}", pages[1])
    };
    assert_eq!(plain.rows, rope.rows);
    assert_eq!(plain.doubt, Some(Doubt::Gaps));

    let [merged] = &pages[2].tables[..] else {
        panic!("{:?}", pages[2])
    };
    assert_eq!(merged.rows[0], ["Region", "2024", "", "2025", ""]);
    assert_eq!(merged.rows[3], ["South", "20", "22", "21", "25"]);
    assert!(merged.merged);

    // The author's own marks would lose the blank cell and put the owner under the notes.
    let [wrapped] = &pages[3].tables[..] else {
        panic!("{:?}", pages[3])
    };
    assert!(wrapped.rows[1][1].ends_with("dry for a full day before the next"));
    assert_eq!(wrapped.rows[3], ["Order fuel", "", "Meera"]);

    assert!(pages[4].tables.is_empty(), "prose is not a table");
}

#[test]
fn scanned_pages_and_broken_files_are_not_called_empty() {
    let (result, pages) = read(&File::open(fixture("scan.pdf")).unwrap(), &tables());
    assert_eq!(result, Ok(4));
    assert!(
        pages
            .iter()
            .all(|page| page.problem == Some(Problem::NeedsOcr))
    );

    let whole = std::fs::read(fixture("tables.pdf")).unwrap();
    assert_eq!(read_bytes(b"not a PDF", &tables()).0, Err(Failure::NotAPdf));
    // It may end with an error or with fewer tables, but it ends.
    for part in 1..8 {
        let _ = read_bytes(&whole[..whole.len() * part / 8], &tables());
    }
    let locked = File::open(fixture("password.pdf")).unwrap();
    assert_eq!(read(&locked, &tables()).0, Err(Failure::PasswordNeeded));
}

/// A page with a grid of 12 columns and `rows` rows, drawn with lines.
fn grid(rows: usize) -> Vec<u8> {
    let (width, height) = (45, 700.0 / rows as f64);
    let mut content = String::from("0.5 w\n");
    for column in 0..=12 {
        content += &format!(
            "{} 50 m {} 750 l S\n",
            20 + column * width,
            20 + column * width
        );
    }
    for row in 0..=rows {
        let y = 750.0 - row as f64 * height;
        content += &format!("20 {y:.2} m {} {y:.2} l S\n", 20 + 12 * width);
    }
    for row in 0..rows {
        for column in 0..12 {
            let y = 750.0 - (row as f64 + 0.8) * height;
            content += &format!(
                "BT /F1 7 Tf {} {y:.2} Td (r{row}c{column}) Tj ET\n",
                23 + column * width
            );
        }
    }
    content.into_bytes()
}

#[test]
fn many_large_tables_stay_within_the_limits() {
    let pages: Vec<_> = (0..60)
        .map(|_| Content {
            resources: String::new(),
            commands: grid(60),
        })
        .collect();
    let bytes = document(&pages, &[]);
    let started = Instant::now();
    let (result, found) = read_bytes(&bytes, &tables());
    println!("60 pages of 720 cells in {:?}", started.elapsed());
    assert_eq!(result, Ok(60));
    assert_eq!(found[59].tables[0].rows.len(), 60);
    assert_eq!(found[59].tables[0].rows[59][11], "r59c11");
    assert_eq!(found[59].tables[0].doubt, None);
    assert!(started.elapsed() < Duration::from_secs(60));

    let small = Options {
        limits: Limits {
            page_text_bytes: 1000,
            ..Limits::default()
        },
        ..tables()
    };
    let (_, found) = read_bytes(&document(&pages[..1], &[]), &small);
    assert_eq!(found[0].problem, Some(Problem::TextLimit));
    assert!(found[0].tables.is_empty());
}
