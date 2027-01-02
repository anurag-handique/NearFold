//! DOC-04: Word, Excel and PowerPoint.

mod common;

use common::*;
use neofile_extract_office::{Kind, Reason};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn word_files_from_real_programs() {
    for name in ["python.docx", "libreoffice.docx"] {
        let mut found = parts(&fixture(name), Kind::Word);
        // LibreOffice stores the same header once per page type.
        found.dedup();
        let expected = pairs(&[
            ("Paragraph 1", "Words before any heading."),
            (
                "Section \"Payment terms\"",
                "Payment terms\nThe invoice is due within thirty days.",
            ),
            (
                "Section \"नवीनीकरण\"",
                "नवीनीकरण\nयह अनुबंध हर साल नवीनीकृत होता है।\nItem\tPrice\nDesk & chair\t1200",
            ),
            ("Footer", "Printed in Guwahati"),
            ("Header", "Confidential draft"),
        ]);
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn excel_files_from_real_programs() {
    // Only LibreOffice calculated the formula. openpyxl stores no result, and none is made up.
    for (name, total) in [
        ("python.xlsx", "Total"),
        ("libreoffice.xlsx", "Total\t\t2999"),
    ] {
        let expected = pairs(&[
            ("Sheet \"Software\", row 1", "Tool\tRenewal\tCost\tActive"),
            (
                "Sheet \"Software\", row 2",
                "Design tool\t2026-03-12\t1499.5\tTRUE",
            ),
            ("Sheet \"Software\", row 5", total),
            (
                "Sheet \"खर्च & more\", row 3",
                "\tचाय <tea>\t2026-04-01 14:30",
            ),
        ]);
        assert_eq!(parts(&fixture(name), Kind::Excel), expected, "{name}");
    }
}

#[test]
fn powerpoint_files_from_real_programs() {
    for name in ["python.pptx", "libreoffice.pptx"] {
        let expected = pairs(&[
            ("Slide 1", "योजना\nOwner\tDarjeeling office"),
            ("Slide 2", "Kickoff\nProject Brahmaputra"),
            (
                "Slide 3",
                "Next steps\nPlan the renewal discussion\nBook a room",
            ),
            ("Slide 3, notes", "Mention the budget"),
        ]);
        assert_eq!(parts(&fixture(name), Kind::PowerPoint), expected, "{name}");
    }
}

#[test]
fn files_from_before_2007() {
    let mut word = parts(&fixture("libreoffice.doc"), Kind::Word);
    // The same header and footer again, for another type of page.
    assert_eq!(word.split_off(5), word[3..5]);
    let expected = pairs(&[
        ("Paragraph 1", "Words before any heading."),
        (
            "Section \"Payment terms\"",
            "Payment terms\nThe invoice is due within thirty days.",
        ),
        (
            "Section \"नवीनीकरण\"",
            "नवीनीकरण\nयह अनुबंध हर साल नवीनीकृत होता है।\nItem\tPrice\nDesk & chair\t1200",
        ),
        ("Header", "Confidential draft"),
        ("Footer", "Printed in Guwahati"),
    ]);
    assert_eq!(word, expected);

    let new = parts(&fixture("libreoffice.xlsx"), Kind::Excel);
    assert_eq!(parts(&fixture("libreoffice.xls"), Kind::Excel), new);

    let expected = pairs(&[
        ("Slide 1", "योजना\nOwner\nDarjeeling office"),
        ("Slide 2", "Kickoff\nProject Brahmaputra"),
        (
            "Slide 3",
            "Next steps\nPlan the renewal discussion\nBook a room",
        ),
        ("Slide 3, notes", "Mention the budget"),
    ]);
    assert_eq!(
        parts(&fixture("libreoffice.ppt"), Kind::PowerPoint),
        expected
    );
}

/// People rename files. The content decides which reader is used within Word, Excel or PowerPoint.
#[test]
fn an_old_file_with_a_new_name_is_still_read() {
    assert_eq!(Kind::from_name("a.doc"), Kind::from_name("a.docx"));
    let bytes = fixture("libreoffice.doc");
    assert_eq!(read(&bytes, Kind::Excel).unwrap_err(), Reason::WrongType);
}

#[test]
fn old_files_with_a_password_or_from_word_95_are_named_as_such() {
    let whole = fixture("libreoffice.doc");
    let utf16 =
        |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let find = |wanted: &[u8]| {
        whole
            .windows(wanted.len())
            .position(|w| w == wanted)
            .unwrap()
    };
    let main = find(&[0xec, 0xa5]);

    let mut locked = whole.clone();
    locked[main + 11] |= 1;
    assert_eq!(
        read(&locked, Kind::Word).unwrap_err(),
        Reason::PasswordProtected
    );

    let mut older = whole.clone();
    older[main + 2..main + 4].copy_from_slice(&[0x65, 0]);
    assert_eq!(read(&older, Kind::Word).unwrap_err(), Reason::Unsupported);

    // New files with a password are kept in the old container.
    let mut wrapped = whole.clone();
    let entry = find(&utf16("WordDocument"));
    let name = utf16("EncryptedPackage");
    wrapped[entry..entry + name.len()].copy_from_slice(&name);
    wrapped[entry + 64] = name.len() as u8 + 2;
    assert_eq!(
        read(&wrapped, Kind::Word).unwrap_err(),
        Reason::PasswordProtected
    );
}

#[test]
fn word_leaves_out_what_the_reader_would_not_see() {
    let body = r#"
        <w:p><w:pPr><w:tabs><w:tab w:val="left"/></w:tabs></w:pPr>
          <w:r><w:t>kept </w:t></w:r>
          <w:ins><w:r><w:t>added</w:t><w:tab/><w:t>&#x41;&amp;B</w:t></w:r></w:ins>
          <w:del><w:r><w:delText>deleted</w:delText></w:r></w:del>
          <w:moveFrom><w:r><w:t>moved</w:t></w:r></w:moveFrom>
          <w:r><w:instrText>HYPERLINK "http://example.invalid"</w:instrText></w:r>
        </w:p>
        <w:p><w:r><mc:AlternateContent>
          <mc:Choice><w:txbxContent><w:p><w:r><w:t>in a box</w:t></w:r></w:p></w:txbxContent></mc:Choice>
          <mc:Fallback><w:txbxContent><w:p><w:r><w:t>in a box</w:t></w:r></w:p></w:txbxContent></mc:Fallback>
        </mc:AlternateContent></w:r><w:r><w:t>around it</w:t></w:r></w:p>"#;
    let expected = pairs(&[("Paragraph 1", "kept added\tA&B\nin a box\naround it")]);
    assert_eq!(parts(&word(body, &[]), Kind::Word), expected);
}

#[test]
fn word_headings_by_style_parent_and_level() {
    let styles = br#"<w:styles>
        <w:style w:styleId="berschrift1"><w:name w:val="heading 1"/></w:style>
        <w:style w:styleId="Mine"><w:name w:val="Mine"/><w:basedOn w:val="berschrift1"/></w:style>
        <w:style w:styleId="LoopA"><w:basedOn w:val="LoopB"/></w:style>
        <w:style w:styleId="LoopB"><w:basedOn w:val="LoopA"/></w:style></w:styles>"#;
    let links = relations(&[
        ("rId1", "styles", "styles.xml"),
        ("rId2", "footnotes", "/word/footnotes.xml"),
        ("rId3", "comments", "comments.xml"),
    ]);
    let paragraph = |settings: &str, text: &str| {
        format!("<w:p><w:pPr>{settings}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>")
    };
    let body = [
        paragraph(r#"<w:pStyle w:val="Mine"/>"#, "First"),
        paragraph(r#"<w:pStyle w:val="LoopA"/>"#, "text"),
        paragraph(r#"<w:outlineLvl w:val="1"/>"#, "Second"),
        // This was a heading before a tracked change and is not one now.
        paragraph(
            r#"<w:pPrChange><w:pPr><w:pStyle w:val="Mine"/></w:pPr></w:pPrChange>"#,
            "more",
        ),
    ]
    .concat();
    let note = b"<w:footnotes><w:footnote><w:p><w:r><w:t>a note</w:t></w:r></w:p></w:footnote></w:footnotes>";
    let bytes = word(
        &body,
        &[
            ("word/_rels/document.xml.rels", links.as_bytes()),
            ("word/styles.xml", styles),
            ("word/footnotes.xml", note),
            ("word/comments.xml", b"<w:comments><w:p>cut sh"),
        ],
    );
    let (found, summary) = read(&bytes, Kind::Word).unwrap();
    let expected = pairs(&[
        ("Section \"First\"", "First\ntext"),
        ("Section \"Second\"", "Second\nmore"),
        ("Footnote", "a note"),
    ]);
    assert_eq!(found, expected);
    // The damaged comments are left out and counted.
    assert_eq!(summary.skipped, 1);
}

#[test]
fn excel_cells_of_every_type() {
    let shared = "<sst><si><t>plain</t></si><si><r><t>two </t></r><r><t>runs</t></r>\
                  <rPh><t>sound</t></rPh></si></sst>";
    let styles = r#"<styleSheet><numFmts><numFmt numFmtId="170" formatCode="d\ mmm"/></numFmts>
        <cellStyleXfs><xf numFmtId="14"/></cellStyleXfs>
        <cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="170"/></cellXfs></styleSheet>"#;
    let rows = r#"
        <row r="3"><c t="s"><v>0</v></c><c t="s"><v>1</v></c><c t="s"><v>99</v></c></row>
        <row><c t="inlineStr"><is><t>inline</t></is></c><c t="str"><f>A1&amp;"x"</f><v>result</v></c></row>
        <row r="9"><c s="1"><v>45351</v></c><c s="2"><v>45351</v></c><c s="0"><v>45351</v></c>
          <c t="b"><v>0</v></c><c t="e"><v>#N/A</v></c><c s="1"/></row>
        <row r="10"><c s="1"/></row>"#;
    let bytes = excel(
        rows,
        &[
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/styles.xml", styles.as_bytes()),
        ],
    );
    let expected = pairs(&[
        ("Sheet \"One\", row 3", "plain\ttwo runs"),
        ("Sheet \"One\", row 4", "inline\tresult"),
        (
            "Sheet \"One\", row 9",
            "2024-02-29\t2024-02-29\t45351\tFALSE\t#N/A",
        ),
    ]);
    assert_eq!(parts(&bytes, Kind::Excel), expected);
}

#[test]
fn one_damaged_slide_does_not_hide_the_others() {
    let bytes = powerpoint(&[Some("one"), Some("<broken"), None, Some("four")]);
    let (found, summary) = read(&bytes, Kind::PowerPoint).unwrap();
    assert_eq!(found, pairs(&[("Slide 1", "one"), ("Slide 4", "four")]));
    assert_eq!(summary.skipped, 2);
}

#[test]
fn macros_and_embedded_files_are_never_read() {
    let macros = b"Sub AutoOpen() SECRET-MACRO End Sub";
    let bytes = word(
        "<w:p><w:r><w:t>visible</w:t></w:r></w:p>",
        &[
            ("word/vbaProject.bin", macros),
            (
                "word/embeddings/inner.docx",
                &word("<w:p><w:t>SECRET-INNER</w:t></w:p>", &[]),
            ),
        ],
    );
    assert_eq!(
        parts(&bytes, Kind::Word),
        pairs(&[("Paragraph 1", "visible")])
    );
}

#[test]
fn links_to_other_places_are_not_followed() {
    // A sheet whose content is said to be elsewhere counts as missing.
    let links = r#"<Relationships><Relationship Id="rId1" Type="x/worksheet"
        Target="http://example.invalid/sheet.xml" TargetMode="External"/></Relationships>"#;
    let bytes = office(
        "xl/workbook.xml",
        r#"<workbook><sheets><sheet name="One" r:id="rId1"/></sheets></workbook>"#,
        &[("xl/_rels/workbook.xml.rels", links.as_bytes())],
    );
    let (found, summary) = read(&bytes, Kind::Excel).unwrap();
    assert_eq!((found.len(), summary.skipped), (0, 1));
}

#[test]
fn the_wrong_kind_of_file_is_named_as_such() {
    let old = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1 and nothing more";
    for (bytes, reason) in [
        (b"This is plain text.".to_vec(), Reason::WrongType),
        (excel("", &[]), Reason::WrongType),
        (zip(&[("a.txt", b"a")]), Reason::WrongType),
        (old.to_vec(), Reason::Damaged),
        (b"PK\x03\x04\x14\0\0\0".to_vec(), Reason::Damaged),
        (Vec::new(), Reason::WrongType),
    ] {
        assert_eq!(read(&bytes, Kind::Word).unwrap_err(), reason);
    }
}
