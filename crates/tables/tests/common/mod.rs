#![allow(dead_code)] // Each test file uses its own part of this.

use nearfold_extract_office::{Kind, Reason};
use nearfold_tables::{Limits, Summary, Table};
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub fn read_with(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
) -> Result<(Vec<Table>, Summary), Reason> {
    let mut tables = Vec::new();
    let summary =
        nearfold_tables::read(Cursor::new(bytes), kind, limits, &|| false, &mut |table| {
            tables.push(table);
        })?;
    assert_eq!(summary.tables, tables.len() as u64);
    Ok((tables, summary))
}

pub fn read(bytes: &[u8], kind: Kind) -> Result<(Vec<Table>, Summary), Reason> {
    read_with(bytes, kind, &Limits::default())
}

pub fn one(bytes: &[u8], kind: Kind) -> Table {
    let (mut tables, _) = read(bytes, kind).unwrap();
    assert_eq!(tables.len(), 1);
    tables.remove(0)
}

/// The files of the Office reader, made with real programs.
pub fn fixture(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../extract-office/tests/fixtures");
    std::fs::read(folder.join(name)).unwrap()
}

fn zip(items: &[(&str, &str)]) -> Vec<u8> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in items {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A relationships file from `(id, type, target)`.
pub fn relations(entries: &[(&str, &str, &str)]) -> String {
    let entries: String = entries
        .iter()
        .map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="http://x/{kind}" Target="{target}"/>"#)
        })
        .collect();
    format!("<Relationships>{entries}</Relationships>")
}

pub fn word(body: &str) -> Vec<u8> {
    zip(&[
        (
            "_rels/.rels",
            &relations(&[("rId1", "officeDocument", "word/document.xml")]),
        ),
        (
            "word/document.xml",
            &format!(r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#),
        ),
    ])
}

/// An Excel file with one sheet called "One".
pub fn excel(sheet: &str, more: &[(&str, &str)]) -> Vec<u8> {
    let root = relations(&[("rId1", "officeDocument", "xl/workbook.xml")]);
    let links = relations(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let mut items = vec![
        ("_rels/.rels", root.as_str()),
        ("xl/_rels/workbook.xml.rels", &links),
        (
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="One" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    items.extend_from_slice(more);
    zip(&items)
}
