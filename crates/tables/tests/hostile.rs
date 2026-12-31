//! Files made to exhaust, confuse or crash the reader.

mod common;

use common::*;
use nearfold_extract_office::{Kind, Reason};
use nearfold_hostile_corpus::{Expected, Format, all};
use nearfold_tables::{Limits, read as read_tables};
use std::io::Cursor;
use std::time::Instant;

/// Every hostile file, read as each kind. It must end soon, and never with a panic.
#[test]
fn the_whole_corpus_ends_cleanly() {
    let files = all();
    let check = &|kind| {
        for file in &files {
            let started = Instant::now();
            let result = read(&file.bytes, kind);
            assert_ne!(
                result.as_ref().err(),
                Some(&Reason::Internal),
                "{file:?} as {kind:?}"
            );
            assert!(started.elapsed().as_secs() < 20, "{file:?} as {kind:?}");
            let own = matches!(
                (file.format, kind),
                (Format::Word, Kind::Word) | (Format::Excel, Kind::Excel)
            );
            if own && file.expected == Expected::Refuse {
                assert!(result.is_err(), "{file:?}");
            }
        }
    };
    std::thread::scope(|scope| {
        for kind in [Kind::Csv, Kind::Word, Kind::Excel] {
            scope.spawn(move || check(kind));
        }
    });
}

#[test]
fn far_corners_of_a_sheet_take_no_memory() {
    let sheet = r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row>
        <row r="1048576"><c r="XFD1048576"><v>2</v></c></row></sheetData></worksheet>"#;
    let (tables, summary) = read(&excel(sheet, &[]), Kind::Excel).unwrap();
    assert!(summary.truncated && tables[0].truncated);
    assert_eq!(tables[0].rows[0], ["1"]);
}

#[test]
fn cells_outside_a_sheet_are_left_out() {
    let sheet = r#"<worksheet><sheetData><row r="4294967295"><c><v>1</v></c><c r="ZZZ1"><v>1</v></c></row>
        <row><c><v>1</v></c></row><row r="0"><c r="A0"><v>1</v></c></row>
        <row r="2"><c><v>good</v></c></row></sheetData></worksheet>"#;
    let table = one(&excel(sheet, &[]), Kind::Excel);
    assert_eq!(table.rows, [vec!["good"]]);
}

#[test]
fn many_tables_over_one_range_stop_at_the_limit() {
    let rows: String = (1..=2000)
        .map(|r| {
            format!(r#"<row r="{r}"><c r="A{r}"><v>{r}</v></c><c r="B{r}"><v>1</v></c></row>"#)
        })
        .collect();
    let sheet = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
    let names: Vec<_> = (0..500)
        .map(|n| {
            (
                format!("r{n}"),
                format!("../tables/t{n}.xml"),
                format!("xl/tables/t{n}.xml"),
            )
        })
        .collect();
    let links: Vec<_> = names
        .iter()
        .map(|(id, target, _)| (id.as_str(), "table", target.as_str()))
        .collect();
    let links = relations(&links);
    let mut more = vec![("xl/worksheets/_rels/sheet1.xml.rels", links.as_str())];
    more.extend(names.iter().map(|(_, _, path)| {
        (
            path.as_str(),
            r#"<table displayName="T" ref="A1:XFD1048576"/>"#,
        )
    }));
    let limits = Limits {
        cells: 100_000,
        ..Limits::default()
    };
    let (tables, summary) = read_with(&excel(&sheet, &more), Kind::Excel, &limits).unwrap();
    assert!(summary.truncated);
    assert!(
        tables
            .iter()
            .map(|t| t.rows.len() * t.columns)
            .sum::<usize>()
            <= 100_000
    );
}

#[test]
fn huge_spans_and_deep_tables() {
    let row = r#"<w:tr><w:trPr><w:gridBefore w:val="99999999"/></w:trPr><w:tc><w:tcPr><w:gridSpan w:val="4000000000"/></w:tcPr><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr>"#;
    let wide = r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="99999999"/></w:tcPr><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr>"#;
    let body = format!("<w:tbl>{}</w:tbl>", format!("{row}{wide}").repeat(5000));
    let (tables, summary) = read(&word(&body), Kind::Word).unwrap();
    assert!(summary.truncated && tables[0].columns <= 16_384);

    let deep = format!(
        "{}<w:p><w:r><w:t>bottom</w:t></w:r></w:p>{}",
        "<w:tbl><w:tr><w:tc>".repeat(300),
        "</w:tc></w:tr></w:tbl>".repeat(300)
    );
    let table = one(&word(&deep), Kind::Word);
    assert_eq!(table.rows, [vec!["bottom"]]);
    let deeper = word(&"<w:tbl><w:tr><w:tc>".repeat(100_000));
    assert_eq!(read(&deeper, Kind::Word).unwrap_err(), Reason::Hostile);
}

#[test]
fn wrong_types_and_cancelling() {
    assert_eq!(
        read(b"%PDF-1.7 text", Kind::Csv).unwrap_err(),
        Reason::WrongType
    );
    assert_eq!(
        read(&word("<w:p/>"), Kind::Excel).unwrap_err(),
        Reason::WrongType
    );
    assert_eq!(
        read(b"a", Kind::PowerPoint).unwrap_err(),
        Reason::Unsupported
    );
    for (bytes, kind) in [(word("<w:p/>"), Kind::Word), (b"a,b".to_vec(), Kind::Csv)] {
        let result = read_tables(
            Cursor::new(bytes),
            kind,
            &Limits::default(),
            &|| true,
            &mut |_| {},
        );
        assert_eq!(result.unwrap_err(), Reason::Cancelled);
    }
}
