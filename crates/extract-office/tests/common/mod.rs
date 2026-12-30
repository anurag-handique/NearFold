#![allow(dead_code)] // Each test file uses its own part of this.

use nearfold_extract_office::{Kind, Limits, Part, Reason, Summary, extract};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Reads `bytes` and returns each piece as `(place, text)`.
pub fn read_with(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
) -> Result<(Vec<(String, String)>, Summary), Reason> {
    let mut parts = Vec::new();
    let mut sink = |part: Part<'_>| parts.push((part.place.to_string(), part.text.to_owned()));
    let summary = extract(Cursor::new(bytes), kind, limits, &|| false, &mut sink)?;
    assert_eq!(summary.parts, parts.len() as u64);
    Ok((parts, summary))
}

pub fn read(bytes: &[u8], kind: Kind) -> Result<(Vec<(String, String)>, Summary), Reason> {
    read_with(bytes, kind, &Limits::default())
}

/// The pieces of a file that must be readable, ready to compare.
pub fn parts(bytes: &[u8], kind: Kind) -> Vec<(String, String)> {
    read(bytes, kind).unwrap().0
}

pub fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(place, text)| (place.to_string(), text.to_string()))
        .collect()
}

pub fn zip(items: &[(&str, &[u8])]) -> Vec<u8> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in items {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A relationships file from `(id, type, target)`.
pub fn relations(entries: &[(&str, &str, &str)]) -> String {
    let entries: String = entries
        .iter()
        .map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="{RELATIONS}/{kind}" Target="{target}"/>"#)
        })
        .collect();
    format!("<Relationships>{entries}</Relationships>")
}

/// A Word file whose main text is `body`, with any further items.
pub fn word(body: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let document = format!(r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#);
    office("word/document.xml", &document, more)
}

pub fn office(main: &str, content: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let root = relations(&[("rId1", "officeDocument", main)]);
    let mut items: Vec<(&str, &[u8])> =
        vec![("_rels/.rels", root.as_bytes()), (main, content.as_bytes())];
    items.extend_from_slice(more);
    zip(&items)
}

/// An Excel file with one sheet called "One", whose `sheetData` holds `rows`.
pub fn excel(rows: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let sheet = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
    let links = relations(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "sharedStrings", "sharedStrings.xml"),
        ("rId3", "styles", "styles.xml"),
    ]);
    let mut items: Vec<(&str, &[u8])> = vec![
        ("xl/_rels/workbook.xml.rels", links.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ];
    items.extend_from_slice(more);
    office(
        "xl/workbook.xml",
        r#"<workbook><sheets><sheet name="One" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        &items,
    )
}

/// A slide show with one text box per slide. A slide given as `None` is missing from the file.
pub fn powerpoint(slides: &[Option<&str>]) -> Vec<u8> {
    let ids: String = (1..=slides.len())
        .map(|n| format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#, 255 + n))
        .collect();
    let names: Vec<_> = (1..=slides.len())
        .map(|n| (format!("rId{n}"), format!("slides/slide{n}.xml")))
        .collect();
    let links: Vec<_> = names
        .iter()
        .map(|(id, path)| (id.as_str(), "slide", path.as_str()))
        .collect();
    let links = relations(&links);
    let slides: Vec<_> = (1..)
        .zip(slides)
        .filter_map(|(n, text)| {
            let text = (*text)?;
            let xml = format!(
                "<p:sld><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:sld>"
            );
            Some((format!("ppt/slides/slide{n}.xml"), xml))
        })
        .collect();
    let mut items: Vec<(&str, &[u8])> = vec![("ppt/_rels/presentation.xml.rels", links.as_bytes())];
    items.extend(
        slides
            .iter()
            .map(|(name, xml)| (name.as_str(), xml.as_bytes())),
    );
    office(
        "ppt/presentation.xml",
        &format!("<p:presentation><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"),
        &items,
    )
}
