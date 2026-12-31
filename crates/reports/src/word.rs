//! A Word file is a ZIP file with a few XML files. Only plain paragraphs and a table are written: no
//! links, fields, macros or pictures.

use crate::{Block, Report, blocks, clean};
use std::io::{self, Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;

const ROOT_LINKS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOCUMENT_LINKS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub(crate) fn write(report: &Report) -> io::Result<Vec<u8>> {
    let mut body = String::new();
    for block in blocks(report) {
        match block {
            Block::Title(text) => paragraph(&mut body, Some("Title"), &text),
            Block::Heading(text) => paragraph(&mut body, Some("Heading1"), text),
            Block::Text(text) => paragraph(&mut body, None, &text),
            Block::Bullet(text) => paragraph(&mut body, Some("Point"), &format!("• {text}")),
            Block::Table(head, rows) => {
                body.push_str(
                    "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>",
                );
                for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                    body.push_str(&format!(
                        "<w:{edge} w:val=\"single\" w:sz=\"4\" w:color=\"A0A0A0\"/>"
                    ));
                }
                body.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
                for width in [3200, 3800, 1100, 1300] {
                    body.push_str(&format!("<w:gridCol w:w=\"{width}\"/>"));
                }
                body.push_str("</w:tblGrid>");
                table_row(&mut body, &head, true);
                for row in &rows {
                    table_row(&mut body, &row.each_ref().map(String::as_str), false);
                }
                body.push_str("</w:tbl>");
                // Word needs a paragraph after a table.
                paragraph(&mut body, None, "");
            }
        }
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <w:document xmlns:w=\"{WORD}\"><w:body>{body}</w:body></w:document>"
    );

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let styles = styles();
    for (name, text) in [
        ("[Content_Types].xml", TYPES),
        ("_rels/.rels", ROOT_LINKS),
        ("word/_rels/document.xml.rels", DOCUMENT_LINKS),
        ("word/styles.xml", &styles),
        ("word/document.xml", &document),
    ] {
        zip.start_file(name, options).map_err(io::Error::other)?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish().map_err(io::Error::other)?.into_inner())
}

fn styles() -> String {
    // Sizes are in half points.
    let style = |id: &str, name: &str, paragraph: &str, run: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>\
             <w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <w:styles xmlns:w=\"{WORD}\">\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
         {}{}{}</w:styles>",
        style(
            "Title",
            "Title",
            "<w:spacing w:after=\"160\"/>",
            "<w:b/><w:sz w:val=\"36\"/>"
        ),
        style(
            "Heading1",
            "heading 1",
            "<w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/>",
            "<w:b/><w:sz w:val=\"28\"/>"
        ),
        style(
            "Point",
            "Point",
            "<w:ind w:left=\"360\" w:hanging=\"360\"/>",
            ""
        ),
    )
}

fn paragraph(out: &mut String, style: Option<&str>, text: &str) {
    out.push_str("<w:p>");
    if let Some(style) = style {
        out.push_str(&format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>"));
    }
    run(out, text, false);
    out.push_str("</w:p>");
}

fn table_row(out: &mut String, cells: &[&str; 4], head: bool) {
    out.push_str("<w:tr>");
    if head {
        out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
    }
    for cell in cells {
        out.push_str("<w:tc><w:p>");
        run(out, cell, head);
        out.push_str("</w:p></w:tc>");
    }
    out.push_str("</w:tr>");
}

fn run(out: &mut String, text: &str, bold: bool) {
    out.push_str("<w:r>");
    if bold {
        out.push_str("<w:rPr><w:b/></w:rPr>");
    }
    for (place, line) in clean(text).split('\n').enumerate() {
        if place > 0 {
            out.push_str("<w:br/>");
        }
        out.push_str("<w:t xml:space=\"preserve\">");
        for sign in line.chars() {
            match sign {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _ => out.push(sign),
            }
        }
        out.push_str("</w:t>");
    }
    out.push_str("</w:r>");
}
