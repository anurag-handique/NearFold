//! A made-up index with the real tables. No file named in it exists.

use neofile_reports::{
    Error, Format, Include, Overwrite, Point, from_files, from_group, render, save,
};
use rusqlite::Connection;
use std::io::{Cursor, Read};

fn index() -> Connection {
    let index = Connection::open_in_memory().unwrap();
    index
        .execute_batch(include_str!("../../../docs/schema.sql"))
        .unwrap();
    index
        .execute_batch(
            "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, '/made-up', 0);
             INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);
             INSERT INTO files (id, dir_id, name, size, modified_ns, added_scan) VALUES
                 (1, 1, 'lease <draft>.pdf', 2048, 0, 1),
                 (2, 1, 'costs.xlsx', 10, NULL, 1);
             INSERT INTO documents (file_id, problem, partial, reader) VALUES (1, NULL, 0, 1);
             INSERT INTO passages (id, file_id, kind, number, text) VALUES
                 (7, 1, 'page', 3, 'The notice period
is two months & a day.');
             INSERT INTO file_groups (id, kind, name) VALUES (1, 'collection', 'Office move');
             INSERT INTO marked_files (id, file_id, root_path, rel_path, name, size, note) VALUES
                 (1, 1, '/made-up', '', 'lease <draft>.pdf', 2048, 'Ask about
the deposit \u{1} soon'),
                 (2, 2, '/made-up', '', 'costs.xlsx', 10, NULL),
                 (3, NULL, '/made-up', '', 'gone.txt', 1, 'old');
             INSERT INTO group_files VALUES (1, 1, 0), (1, 2, 0), (1, 3, 0);",
        )
        .unwrap();
    index
}

fn all(points: Vec<Point>) -> Include {
    Include {
        files: true,
        notes: true,
        points,
    }
}

fn point(passages: &[i64]) -> Point {
    Point {
        text: "Notice is two months.".into(),
        passages: passages.to_vec(),
    }
}

#[test]
fn every_point_keeps_its_source() {
    let include = all(vec![point(&[7]), point(&[7, 7])]);
    let report = from_group(&index(), 1, &include, 0).unwrap();
    assert_eq!(report.left_out, 1);
    assert_eq!(report.sources.len(), 1);
    assert_eq!(report.points[1].sources, [1]);
    let text = String::from_utf8(render(&report, Format::Markdown).unwrap()).unwrap();
    for expected in [
        "# Office move",
        "- Notice is two months. \\[1\\]",
        "\\[1\\] lease &lt;draft&gt;.pdf, page 3 (/made-up)",
        "\u{201c}The notice period is two months &amp; a day.\u{201d}",
        "| lease &lt;draft&gt;.pdf | /made-up | 2.0 KB | 1970-01-01 |",
        "| costs.xlsx | /made-up | 10 bytes | unknown |",
        "Ask about the deposit soon",
        "no longer in the index: 1.",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
}

#[test]
fn a_claim_without_a_source_is_refused() {
    let index = index();
    let run = |points| from_group(&index, 1, &all(points), 0);
    assert!(matches!(run(vec![point(&[])]), Err(Error::NoSource)));
    assert!(matches!(run(vec![point(&[99])]), Err(Error::StaleSource)));
    assert!(matches!(
        from_group(&index, 5, &all(Vec::new()), 0),
        Err(Error::NotFound)
    ));
}

#[test]
fn only_what_was_ticked() {
    let report = from_files(&index(), "Two", &[2, 1], &Include::default(), 0).unwrap();
    assert_eq!(report.files, None);
    assert!(report.notes.is_empty() && report.points.is_empty());
    let text = String::from_utf8(render(&report, Format::Markdown).unwrap()).unwrap();
    assert!(!text.contains("costs"), "{text}");
}

#[test]
fn a_word_file_with_well_formed_parts() {
    let include = all(vec![point(&[7])]);
    let report = from_group(&index(), 1, &include, 0).unwrap();
    let bytes = render(&report, Format::Word).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(zip.len(), 5);
    for place in 0..zip.len() {
        let mut xml = String::new();
        zip.by_index(place)
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        let mut reader = quick_xml::Reader::from_str(&xml);
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Eof => break,
                _ => continue,
            }
        }
        assert!(!xml.contains('\u{1}'));
    }
    let mut document = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(document.contains("lease &lt;draft&gt;.pdf"));
    assert!(document.contains("<w:tbl>"));
}

#[test]
fn saving_asks_before_it_replaces() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let target = temp.path().join("report.md");
    let report = from_files(&index(), "x", &[1], &all(Vec::new()), 0).unwrap();
    let run = |overwrite| save(&report, Format::Markdown, &target, &data, overwrite);
    run(Overwrite::Refuse).unwrap();
    assert!(matches!(
        run(Overwrite::Refuse),
        Err(Error::Save(neofile_export::Error::Exists))
    ));
    run(Overwrite::Replace).unwrap();
    assert!(save(&report, Format::Word, &target, &data, Overwrite::Replace).is_err());
}
