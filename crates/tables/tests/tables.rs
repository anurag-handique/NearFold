//! DOC-08: ordinary tables, their source, and the CSV made from them.

mod common;

use common::*;
use nearfold_extract_office::{Kind, Limits as FileLimits, Reason, extract};
use nearfold_tables::{Limits, Place};
use std::io::Cursor;

#[test]
fn csv_is_one_table_with_its_rows() {
    let text =
        "\n\nRegion,Q1,Note\nNorth,\"4,12,000\",\"two\n\nlines\"\nSouth,,\"a \"\"b\"\"\"\n\n";
    let table = one(text.as_bytes(), Kind::Csv);
    assert_eq!(
        table.rows,
        [
            vec!["Region", "Q1", "Note"],
            vec!["North", "4,12,000", "two\n\nlines"],
            vec!["South", "", "a \"b\""],
        ]
    );
    assert_eq!(table.columns, 3);
    assert_eq!(table.place, Place::Rows { first: 3, last: 5 });
}

#[test]
fn csv_separators_and_blank_first_cells() {
    for text in [
        ";A;B\n1;1,5;2",
        "\tA\tB\n1\t1,5\t2",
        "|A|B\n1|1,5|2",
        "sep=;\n;A;B\n1;1,5;2",
    ] {
        let table = one(text.as_bytes(), Kind::Csv);
        assert_eq!(
            table.rows,
            [vec!["", "A", "B"], vec!["1", "1,5", "2"]],
            "{text}"
        );
    }
    // A quote that never closes is only a mark.
    let table = one(b"a,b\n\"c,d\ne,f", Kind::Csv);
    assert_eq!(
        table.rows,
        [vec!["a", "b"], vec!["\"c", "d"], vec!["e", "f"]]
    );
}

#[test]
fn long_csv_files_keep_every_row() {
    // The text reader hands such a file over in many pieces.
    let long = "x".repeat(40_000);
    let mut text = String::from("n,text\n");
    for n in 0..5000 {
        text += &format!("{n},\"चित्र\n\n{n}\"\n");
    }
    text += &format!("last,{long}\nend,1\n");
    let table = one(text.as_bytes(), Kind::Csv);
    assert_eq!(table.rows.len(), 5003);
    for n in 0..5000 {
        assert_eq!(table.rows[n + 1], [n.to_string(), format!("चित्र\n\n{n}")]);
    }
    assert_eq!(table.rows[5001], ["last", &long]);
    assert_eq!(table.rows[5002], ["end", "1"]);
}

const WORD: &str = r#"
    <w:p><w:r><w:t>Quarterly results</w:t></w:r></w:p><w:p/>
    <w:tbl><w:tblPr/><w:tblGrid/>
      <w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Region</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>Q1</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>North</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>East</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>4</w:t></w:r><w:r><w:t>12</w:t></w:r></w:p><w:p><w:r><w:t>about</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
            <w:tc><w:p/></w:tc>
            <w:tc><w:p><w:r><w:t>7</w:t></w:r><w:del><w:r><w:delText>8</w:delText></w:r></w:del></w:p></w:tc></w:tr>
      <w:tr><w:trPr><w:del w:id="1"/></w:trPr><w:tc><w:p><w:del><w:r><w:delText>gone</w:delText></w:r></w:del></w:p></w:tc></w:tr>
      <w:tr><w:trPr><w:gridBefore w:val="1"/></w:trPr><w:tc><w:p><w:r><w:t>late</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:p><w:r><w:t>Second</w:t></w:r></w:p>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>outer</w:t></w:r></w:p>
      <w:tbl><w:tr><w:tc><w:p><w:r><w:t>in</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>side</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
      <w:p/></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;

#[test]
fn word_tables_with_merged_deleted_and_nested_cells() {
    let bytes = word(WORD);
    let (tables, summary) = read(&bytes, Kind::Word).unwrap();
    assert_eq!(summary.tables, 2);
    let [first, second] = &tables[..] else {
        panic!("{tables:?}")
    };
    assert_eq!(
        first.rows,
        [
            vec!["Region", "", "Q1"],
            vec!["North", "East", "412\nabout"],
            vec!["", "", "7"],
            vec!["", "late"],
        ]
    );
    assert!(first.merged && !first.nested);
    assert_eq!(first.columns, 3);
    assert_eq!(
        first.place.to_string(),
        "Table 1, after \"Quarterly results\""
    );
    assert_eq!(second.rows, [vec!["outer\nin side", "b"]]);
    assert!(second.nested && !second.merged);
    assert_eq!(second.place.to_string(), "Table 2, after \"Second\"");
}

#[test]
fn word_paragraphs_are_counted_like_in_the_text() {
    let bytes = word(
        &"<w:p><w:r><w:t>before</w:t></w:r></w:p>"
            .repeat(300)
            .replace("before", &"before ".repeat(100))
            .replacen("<w:p>", &format!("{WORD}<w:p>"), 1),
    );
    let (tables, _) = read(&bytes, Kind::Word).unwrap();
    let mut starts = Vec::new();
    extract(
        Cursor::new(&bytes),
        Kind::Word,
        &FileLimits::default(),
        &|| false,
        &mut |part| {
            if let nearfold_extract_office::Place::Section { paragraph, .. } = part.place {
                starts.push((*paragraph, part.text.to_owned()));
            }
        },
    )
    .unwrap();
    let Place::Document { paragraph, .. } = tables[0].place else {
        panic!()
    };
    // "Quarterly results" and an empty one come first.
    assert_eq!(paragraph, 3);
    let Place::Document { paragraph, .. } = tables[1].place else {
        panic!()
    };
    // The table has five paragraphs. The first piece of the text holds everything up to its end, and as
    // many of the later paragraphs as fit.
    let inside = starts[0].1.matches("before before").count() / 50;
    assert!(starts[1].1.starts_with("before"));
    assert_eq!(starts[1].0, paragraph + 5 + inside as u64);
}

#[test]
fn excel_sheets_ranges_dates_and_defined_tables() {
    let rows = r#"
        <row r="2"><c r="B2" t="s"><v>0</v></c><c r="C2" t="inlineStr"><is><t>Paid on</t></is></c><c r="D2" t="str"><v>Total</v></c></row>
        <row r="3"><c r="B3"><v>0.10000000000000001</v></c><c r="C3" s="1"><v>45351</v></c><c r="D3"><f>B3*2</f><v>0.2</v></c></row>
        <row r="5"><c r="C5" t="b"><v>1</v></c><c r="D5"><f>NOW()</f></c><c r="E5" t="str"><f>""</f><v></v></c></row>
        <row r="9"><c r="F9"><v>-4</v></c></row>"#;
    let sheet = format!(
        r#"<worksheet><sheetData>{rows}</sheetData><mergeCells count="1"><mergeCell ref="B5:B6"/></mergeCells></worksheet>"#
    );
    let bytes = excel(
        &sheet,
        &[
            (
                "xl/sharedStrings.xml",
                "<sst><si><r><t>Reg</t></r><r><t>ion</t></r><rPh><t>x</t></rPh></si></sst>",
            ),
            (
                "xl/styles.xml",
                r#"<styleSheet><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                &relations(&[("rId1", "table", "../tables/table1.xml")]),
            ),
            (
                "xl/tables/table1.xml",
                r#"<table name="Bills" displayName="Bills" ref="B2:D3"><autoFilter ref="B2:D3"/></table>"#,
            ),
        ],
    );
    let (tables, _) = read(&bytes, Kind::Excel).unwrap();
    let [all, bills] = &tables[..] else {
        panic!("{tables:?}")
    };
    assert_eq!(all.place.to_string(), "Sheet \"One\", B2:F9");
    // Blank rows stay, so that the third row is row 4 of the sheet.
    assert_eq!(all.rows.len(), 8);
    assert_eq!(all.rows[0], ["Region", "Paid on", "Total"]);
    assert_eq!(all.rows[1], ["0.1", "2024-02-29", "0.2"]);
    assert!(all.rows[2].is_empty());
    assert_eq!(all.rows[3], ["", "TRUE"]);
    assert_eq!(all.rows[7], ["", "", "", "", "-4"]);
    assert_eq!((all.merged, all.uncalculated), (true, 1));
    assert_eq!(
        bills.place.to_string(),
        "Sheet \"One\", B2:D3, table \"Bills\""
    );
    assert_eq!(bills.rows, all.rows[..2]);
    assert_eq!((bills.merged, bills.uncalculated), (false, 0));
}

#[test]
fn files_from_real_programs() {
    for name in [
        "python.xlsx",
        "libreoffice.xlsx",
        "python.docx",
        "libreoffice.docx",
    ] {
        let kind = if name.ends_with("xlsx") {
            Kind::Excel
        } else {
            Kind::Word
        };
        let bytes = fixture(name);
        let (tables, summary) = read(&bytes, kind).unwrap();
        assert!(
            summary.tables > 0 && !summary.truncated && summary.skipped == 0,
            "{name}"
        );
        // Every cell is also in the text of the file.
        let mut text = String::new();
        extract(
            Cursor::new(&bytes),
            kind,
            &FileLimits::default(),
            &|| false,
            &mut |part| {
                text += part.text;
                text += "\n";
            },
        )
        .unwrap();
        for cell in tables.iter().flat_map(|table| table.rows.iter().flatten()) {
            for line in cell.lines() {
                assert!(text.contains(line), "{name}: {line}");
            }
        }
    }
    for (name, kind) in [
        ("libreoffice.doc", Kind::Word),
        ("libreoffice.xls", Kind::Excel),
    ] {
        assert_eq!(
            read(&fixture(name), kind).unwrap_err(),
            Reason::Unsupported,
            "{name}"
        );
    }
}

#[test]
fn csv_export_has_the_source_and_reads_back_the_same() {
    let mut table = one(
        "Name;Change;Note\nउत्तर;-4,9%;\"x, \"\"y\"\"\nz\"\nSouth;=1+1;".as_bytes(),
        Kind::Csv,
    );
    let mut out = Vec::new();
    let export = table.write_csv("sales, 2026.csv", &mut out).unwrap();
    assert_eq!(
        String::from_utf8(out.clone()).unwrap(),
        "\u{feff}Name,Change,Note\r\nउत्तर,\"-4,9%\",\"x, \"\"y\"\"\nz\"\r\nSouth,'=1+1,\r\n\
         \r\nSource,\"sales, 2026.csv\",Rows 1 to 3\r\n"
    );
    assert_eq!(export.guarded, 1);

    let again = one(&out, Kind::Csv);
    table.rows[2][1].insert(0, '\'');
    assert_eq!(again.rows[..3], table.rows);
    assert_eq!(again.rows[4], ["Source", "sales, 2026.csv", "Rows 1 to 3"]);
}

#[test]
fn a_file_name_cannot_be_a_formula_either() {
    let table = one(b"a,b", Kind::Csv);
    let mut out = Vec::new();
    table.write_csv("=run().csv", &mut out).unwrap();
    assert!(
        String::from_utf8(out)
            .unwrap()
            .ends_with("Source,'=run().csv,Row 1\r\n")
    );
}

#[test]
fn text_stays_out_of_debug_output() {
    let table = one(b"secret,b", Kind::Csv);
    assert!(!format!("{table:?}").contains("secret"));
}

#[test]
fn limits_cut_and_say_so() {
    let text = "a,b\n".repeat(100);
    let limits = Limits {
        cells: 20,
        ..Limits::default()
    };
    let (tables, summary) = read_with(text.as_bytes(), Kind::Csv, &limits).unwrap();
    assert!(summary.truncated && tables[0].truncated);
    assert_eq!(tables[0].rows.len(), 10);

    let mut limits = Limits::default();
    limits.file.output_bytes = 40;
    let (tables, summary) = read_with(&word(WORD), Kind::Word, &limits).unwrap();
    assert!(summary.truncated && tables.len() < 3);
    let (_, summary) = read_with(text.as_bytes(), Kind::Csv, &limits).unwrap();
    assert!(summary.truncated);
}
