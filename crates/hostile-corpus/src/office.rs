use crate::Category::{
    Control, Damaged, DecompressionLimit, DeepNesting, Encoding, Misleading, Reference,
};
use crate::Expected::{Read, ReadOrRefuse, Refuse};
use crate::zip::{self, Entry};
use crate::{Format, HostileFile, ORDINARY};

const DOCUMENT: &str = "word/document.xml";
const SHEET: &str = "xl/worksheets/sheet1.xml";
const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const S: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
const RELATION: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PIECES: &str = "A clean error, or the parts that can still be read.";

fn relations(list: &[(&str, &str)]) -> String {
    let list: String = list
        .iter()
        .enumerate()
        .map(|(index, (kind, target))| {
            let id = index + 1;
            format!("<Relationship Id=\"rId{id}\" Type=\"{RELATION}/{kind}\" Target=\"{target}\"/>")
        })
        .collect();
    format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{list}</Relationships>"
    )
}

/// The items that every file needs. `parts` are paths with their content types.
fn package(main: &str, parts: &[(&str, &str)]) -> Vec<Entry> {
    let parts: String = parts
        .iter()
        .map(|(path, kind)| {
            format!("<Override PartName=\"/{path}\" ContentType=\"application/vnd.openxmlformats-officedocument.{kind}+xml\"/>")
        })
        .collect();
    let types = format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>{parts}</Types>"
    );
    vec![
        Entry::deflated("[Content_Types].xml", types.as_bytes()),
        Entry::deflated(
            "_rels/.rels",
            relations(&[("officeDocument", main)]).as_bytes(),
        ),
    ]
}

fn word_entries(document: Entry) -> Vec<Entry> {
    let mut entries = package(DOCUMENT, &[(DOCUMENT, "wordprocessingml.document.main")]);
    entries.push(document);
    entries
}

/// A Word file from the XML inside its body.
pub fn word(body: &str) -> Vec<u8> {
    zip::build(&word_entries(Entry::deflated(
        DOCUMENT,
        word_xml(body).as_bytes(),
    )))
}

fn word_xml(body: &str) -> String {
    format!("<w:document {W}><w:body>{body}</w:body></w:document>")
}

pub fn paragraph(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

/// An Excel file. Each sheet has a name, the XML of its rows, and whether it is hidden.
pub fn excel(sheets: &[(&str, &str, bool)]) -> Vec<u8> {
    zip::build(&excel_entries(sheets))
}

fn excel_entries(sheets: &[(&str, &str, bool)]) -> Vec<Entry> {
    let paths: Vec<String> = (1..=sheets.len())
        .map(|number| format!("xl/worksheets/sheet{number}.xml"))
        .collect();
    let mut parts = vec![("xl/workbook.xml", "spreadsheetml.sheet.main")];
    parts.extend(
        paths
            .iter()
            .map(|path| (path.as_str(), "spreadsheetml.worksheet")),
    );
    let mut entries = package("xl/workbook.xml", &parts);
    let list: String = sheets
        .iter()
        .zip(1..)
        .map(|((name, _, hidden), number)| {
            let state = if *hidden { " state=\"hidden\"" } else { "" };
            format!("<sheet name=\"{name}\" sheetId=\"{number}\"{state} r:id=\"rId{number}\"/>")
        })
        .collect();
    let workbook =
        format!("<workbook {S} xmlns:r=\"{RELATION}\"><sheets>{list}</sheets></workbook>");
    entries.push(Entry::deflated("xl/workbook.xml", workbook.as_bytes()));
    let targets: Vec<(&str, &str)> = paths
        .iter()
        .map(|path| ("worksheet", path.trim_start_matches("xl/")))
        .collect();
    entries.push(Entry::deflated(
        "xl/_rels/workbook.xml.rels",
        relations(&targets).as_bytes(),
    ));
    for (path, (_, rows, _)) in paths.iter().zip(sheets) {
        let sheet = format!("<worksheet {S}><sheetData>{rows}</sheetData></worksheet>");
        entries.push(Entry::deflated(path, sheet.as_bytes()));
    }
    entries
}

pub fn cell(at: &str, text: &str) -> String {
    format!("<c r=\"{at}\" t=\"inlineStr\"><is><t>{text}</t></is></c>")
}

pub fn row(number: u64, cells: &str) -> String {
    format!("<row r=\"{number}\">{cells}</row>")
}

/// A PowerPoint file with one slide. It has no design, so PowerPoint itself may offer to repair it.
pub fn powerpoint(text: &str, notes: Option<&str>) -> Vec<u8> {
    let names = format!(
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{RELATION}\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\""
    );
    let shape = |text: &str| {
        format!(
            "<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
             <p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Text\"/><p:cNvSpPr/>\
             <p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld>"
        )
    };
    let mut entries = package(
        "ppt/presentation.xml",
        &[
            ("ppt/presentation.xml", "presentationml.presentation.main"),
            ("ppt/slides/slide1.xml", "presentationml.slide"),
        ],
    );
    let mut add = |path: &str, content: String| {
        entries.push(Entry::deflated(path, content.as_bytes()));
    };
    add(
        "ppt/presentation.xml",
        format!(
            "<p:presentation {names}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
        ),
    );
    add(
        "ppt/_rels/presentation.xml.rels",
        relations(&[("slide", "slides/slide1.xml")]),
    );
    add(
        "ppt/slides/slide1.xml",
        format!("<p:sld {names}>{}</p:sld>", shape(text)),
    );
    if let Some(notes) = notes {
        add(
            "ppt/slides/_rels/slide1.xml.rels",
            relations(&[("notesSlide", "../notesSlides/notesSlide1.xml")]),
        );
        add(
            "ppt/notesSlides/notesSlide1.xml",
            format!("<p:notes {names}>{}</p:notes>", shape(notes)),
        );
    }
    zip::build(&entries)
}

/// The start of a `.doc` file: a header, a sector table and a folder list. In the table, the folder
/// list goes on in `next`.
fn old_office(next: u32) -> Vec<u8> {
    const FREE: u32 = 0xffff_ffff;
    const END: u32 = 0xffff_fffe;
    let mut out = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    out.extend([0; 16]);
    for number in [0x3e_u16, 3, 0xfffe, 9, 6, 0, 0, 0] {
        out.extend(number.to_le_bytes());
    }
    // Sector table: 1 sector. Folder list: starts at sector 1. No small or extra tables.
    for number in [0, 1, 1, 0, 4096, END, 0, END, 0, 0] {
        out.extend(u32::to_le_bytes(number));
    }
    out.resize(512, 0xff);
    out.extend(0xffff_fffd_u32.to_le_bytes());
    out.extend(next.to_le_bytes());
    out.resize(1024, 0xff);
    for (name, kind, child) in [("Root Entry", 5, 1), ("WordDocument", 2, FREE)] {
        let mut item: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let length = item.len() as u16 + 2;
        item.resize(64, 0);
        item.extend(length.to_le_bytes());
        item.extend([kind, 1]);
        for number in [FREE, FREE, child] {
            item.extend(number.to_le_bytes());
        }
        item.resize(116, 0);
        item.extend(END.to_le_bytes());
        item.resize(128, 0);
        out.extend(item);
    }
    out.resize(1536, 0);
    out
}

pub fn add(files: &mut Vec<HostileFile>) {
    let body = paragraph(ORDINARY);
    let docx = word(&body);
    let rows = row(1, &cell("A1", ORDINARY));
    let xlsx = excel(&[("Sheet", &rows, false)]);
    let pptx = powerpoint(ORDINARY, None);
    let from_xml =
        |xml: String| zip::build(&word_entries(Entry::deflated(DOCUMENT, xml.as_bytes())));
    use Format::{Excel, OldOffice, PowerPoint, Word};

    for (path, format, bytes) in [
        ("office/ordinary.docx", Word, &docx),
        ("office/ordinary.xlsx", Excel, &xlsx),
        ("office/ordinary.pptx", PowerPoint, &pptx),
    ] {
        files.push(
            HostileFile::new(
                path,
                Control,
                format,
                bytes.clone(),
                "An ordinary file with one line of text.",
                Read,
                "The text is read.",
            )
            .text(&[ORDINARY]),
        );
    }
    for (path, format, bytes) in [
        ("office/cut-in-half.docx", Word, &docx),
        ("office/cut-in-half.xlsx", Excel, &xlsx),
        ("office/cut-in-half.pptx", PowerPoint, &pptx),
    ] {
        files.push(HostileFile::new(
            path,
            Damaged,
            format,
            bytes[..bytes.len() / 2].to_vec(),
            "The first half of an ordinary file. The directory at the end is gone.",
            Refuse,
            "A clean error: damaged.",
        ));
    }
    files.push(HostileFile::new(
        "office/empty.docx",
        Damaged,
        Format::Unknown,
        Vec::new(),
        "No bytes at all.",
        Refuse,
        "A clean error.",
    ));

    let mut entries = word_entries(Entry::deflated(DOCUMENT, word_xml(&body).as_bytes()));
    let document = entries.len() - 1;
    let whole = entries.clone();
    let middle = entries[document].packed.len() / 2;
    entries[document].packed[middle] ^= 0xff;
    files.push(HostileFile::new(
        "office/changed-byte.docx",
        Damaged,
        Word,
        zip::build(&entries),
        "One byte of the compressed text has changed, so its checksum is wrong.",
        ReadOrRefuse,
        PIECES,
    ));
    files.push(HostileFile::new(
        "office/no-main-text.docx",
        Damaged,
        Word,
        zip::build(&whole[..document]),
        "The item that holds the text is missing.",
        Refuse,
        "A clean error: damaged.",
    ));
    let xml = word_xml(&(body.clone() + &paragraph("second paragraph")));
    files.push(HostileFile::new(
        "office/xml-cut-short.docx",
        Damaged,
        Word,
        from_xml(xml[..xml.len() - 60].to_owned()),
        "A sound ZIP file whose XML stops in the middle of a tag.",
        ReadOrRefuse,
        PIECES,
    ));
    files.push(HostileFile::new(
        "office/wrong-closing-tags.docx",
        Damaged,
        Word,
        from_xml(format!(
            "<w:document {W}><w:body><w:p><w:r><w:t>{ORDINARY}</w:p></w:t></w:r></w:document>"
        )),
        "XML tags that close in the wrong order.",
        ReadOrRefuse,
        PIECES,
    ));
    let mut entries = excel_entries(&[("Good", &rows, false), ("Gone", "", false)]);
    entries.pop();
    files.push(HostileFile::new(
        "office/missing-sheet.xlsx",
        Damaged,
        Excel,
        zip::build(&entries),
        "Lists two sheets, but one of them is not in the file.",
        ReadOrRefuse,
        "The good sheet is read and the other is reported, or a clean error.",
    ));
    let odd = "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>4294967295</v></c><c r=\"B1\" t=\"s\"><v>-1</v></c></row>";
    files.push(HostileFile::new(
        "office/missing-shared-text.xlsx",
        Damaged,
        Excel,
        excel(&[("Sheet", odd, false)]),
        "Cells that point to entry 4,294,967,295 and entry -1 of a text list that does not exist.",
        ReadOrRefuse,
        "The numbers are checked before use. A clean error, or a sheet without that text.",
    ));
    let far = row(
        u64::MAX,
        &(cell("ZZZZZZZZ18446744073709551615", ORDINARY) + &cell("", ORDINARY)),
    );
    files.push(HostileFile::new(
        "office/impossible-cell.xlsx",
        Misleading,
        Excel,
        excel(&[("Sheet", &far, false)]),
        "Text in a row and column far beyond what Excel allows.",
        ReadOrRefuse,
        "No numbers overflow, and no memory is reserved for the empty cells before it.",
    ));
    let mut entries = whole.clone();
    entries.push(Entry::deflated(
        DOCUMENT,
        word_xml(&paragraph("a different text")).as_bytes(),
    ));
    files.push(HostileFile::new(
        "office/two-main-texts.docx",
        Misleading,
        Word,
        zip::build(&entries),
        "Two items with the same name and different text, so that two programs can show two documents.",
        ReadOrRefuse,
        "A clean error is best. Never both texts mixed together.",
    ));
    let mut entries = whole.clone();
    entries[document].flags |= zip::ENCRYPTED;
    files.push(HostileFile::new(
        "office/marked-encrypted.docx",
        Misleading,
        Word,
        zip::build(&entries),
        "The text is marked as encrypted, although it is not.",
        Refuse,
        "A clean error: password protected or damaged.",
    ));

    let entity = |definitions: &str, name: &str| {
        from_xml(format!(
            "<!DOCTYPE d [{definitions}]>{}",
            word_xml(&paragraph(&format!("&{name};")))
        ))
    };
    // 10 characters, ten times over, five times: 1 MB in all.
    let mut definitions = "<!ENTITY e0 \"0123456789\">".to_owned();
    for level in 1..=5 {
        let before = format!("&e{};", level - 1).repeat(10);
        definitions += &format!("<!ENTITY e{level} \"{before}\">");
    }
    files.push(
        HostileFile::new(
            "office/growing-entities.docx",
            DecompressionLimit,
            Word,
            entity(&definitions, "e5"),
            "XML shortcuts made of other shortcuts, which grow to 1 MB of text. A small form of the \
             \"billion laughs\" file.",
            ReadOrRefuse,
            "Shortcuts defined by a document are not expanded. A clean error is best.",
        )
        .unpacks_to(1 << 20),
    );
    files.push(HostileFile::new(
        "office/entity-circle.docx",
        Reference,
        Word,
        entity("<!ENTITY a \"&b;\"><!ENTITY b \"&a;\">", "a"),
        "Two XML shortcuts that are defined by each other.",
        ReadOrRefuse,
        "Not expanded. A clean error is best.",
    ));
    files.push(HostileFile::new(
        "office/outside-entity.docx",
        Reference,
        Word,
        entity(
            "<!ENTITY a SYSTEM \"file:///nearfold-does-not-exist/secret.txt\">\
             <!ENTITY b SYSTEM \"http://nearfold.invalid/secret.txt\">",
            "a",
        ),
        "XML shortcuts to a file that does not exist and an address that cannot exist.",
        ReadOrRefuse,
        "No other file is opened and no address is contacted. A clean error is best.",
    ));
    let mut entries = whole.clone();
    let outside = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{RELATION}/attachedTemplate\" Target=\"http://nearfold.invalid/template.dotm\" TargetMode=\"External\"/>\
         <Relationship Id=\"rId2\" Type=\"{RELATION}/header\" Target=\"../../../../nearfold-does-not-exist/header.xml\"/>\
         </Relationships>"
    );
    entries.push(Entry::deflated(
        "word/_rels/document.xml.rels",
        outside.as_bytes(),
    ));
    files.push(HostileFile::new(
        "office/outside-links.docx",
        Reference,
        Word,
        zip::build(&entries),
        "Asks for a template from an address that cannot exist, and for a header outside the file.",
        ReadOrRefuse,
        "The text is read without the template and the header, or a clean error. No other file is \
         opened and no address is contacted.",
    ));

    let deep = 20_000;
    let table = "<w:tbl><w:tr><w:tc>";
    let table_end = "</w:tc></w:tr></w:tbl>";
    files.push(HostileFile::new(
        "office/deep-tables.docx",
        DeepNesting,
        Word,
        word(&(table.repeat(deep) + &body + &table_end.repeat(deep))),
        "20,000 tables inside each other.",
        ReadOrRefuse,
        "The stack does not run out. A clean error, or the text.",
    ));
    let wrapper = "<x>".repeat(deep) + &"</x>".repeat(deep);
    files.push(HostileFile::new(
        "office/deep-unknown-tags.xlsx",
        DeepNesting,
        Excel,
        excel(&[("Sheet", &(rows.clone() + &wrapper), false)]),
        "20,000 unknown tags inside each other, after an ordinary row.",
        ReadOrRefuse,
        "The stack does not run out. A clean error, or the text.",
    ));

    let start = format!("<w:document {W}><w:body>{body}");
    let empty = "<w:p></w:p>".repeat(10_000);
    let large = Entry::repeated(
        DOCUMENT,
        start.as_bytes(),
        empty.as_bytes(),
        220,
        b"</w:body></w:document>",
    );
    let size = u64::from(large.size);
    files.push(
        HostileFile::new(
            "office/large-when-unpacked.docx",
            DecompressionLimit,
            Word,
            zip::build(&word_entries(large.clone())),
            "The text unpacks to 24 MB of empty paragraphs.",
            ReadOrRefuse,
            "Unpacking stops at the reader's limit. A clean error, or the text if the limit is higher.",
        )
        .unpacks_to(size + 4096),
    );
    let mut lying = large;
    lying.size = 100;
    files.push(
        HostileFile::new(
            "office/hidden-size.docx",
            DecompressionLimit,
            Word,
            zip::build(&word_entries(lying)),
            "The same 24 MB, but the file claims that it unpacks to 100 bytes.",
            ReadOrRefuse,
            "The limit counts what comes out and does not trust the claim. A clean error, or the text.",
        )
        .unpacks_to(size + 4096),
    );
    let sheet = excel_entries(&[("Sheet", "", false)]);
    let mut entries: Vec<Entry> = sheet[..sheet.len() - 1].to_vec();
    let start = format!("<worksheet {S}><sheetData>{rows}");
    let blank = "<row></row>".repeat(10_000);
    let large = Entry::repeated(
        SHEET,
        start.as_bytes(),
        blank.as_bytes(),
        220,
        b"</sheetData></worksheet>",
    );
    let size = u64::from(large.size);
    entries.push(large);
    files.push(
        HostileFile::new(
            "office/large-when-unpacked.xlsx",
            DecompressionLimit,
            Excel,
            zip::build(&entries),
            "A sheet that unpacks to 24 MB: 2.2 million empty rows.",
            ReadOrRefuse,
            "Unpacking stops at the reader's limit. A clean error, or the text if the limit is higher.",
        )
        .unpacks_to(size + 4096),
    );
    let mut bytes = vec![0xff, 0xfe];
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>{}",
        word_xml(&body)
    );
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    files.push(HostileFile::new(
        "office/utf-16.docx",
        Encoding,
        Word,
        zip::build(&word_entries(Entry::deflated(DOCUMENT, &bytes))),
        "The XML is stored as UTF-16, which the format allows but hardly any program writes.",
        ReadOrRefuse,
        "The text, or a clean error. Never unreadable characters as if they were the text.",
    ));

    const END: u32 = 0xffff_fffe;
    for (path, bytes, category, description) in [
        (
            "office/old-header-only.doc",
            old_office(END)[..512].to_vec(),
            Damaged,
            "The first 512 bytes of an old Word file. Everything they point to is missing.",
        ),
        (
            "office/old-without-text.xls",
            old_office(END),
            Damaged,
            "A sound container from before 2007 that holds an empty Word text and no sheets.",
        ),
        (
            "office/old-circle.doc",
            old_office(1),
            Reference,
            "An old container whose list of items goes on in itself, for ever.",
        ),
        (
            "office/old-past-end.ppt",
            old_office(0x00ff_ffff),
            Damaged,
            "An old container whose list of items goes on 8 GB past the end of the file.",
        ),
    ] {
        files.push(HostileFile::new(
            path,
            category,
            OldOffice,
            bytes,
            description,
            Refuse,
            "A clean error: damaged or wrong type.",
        ));
    }
}
