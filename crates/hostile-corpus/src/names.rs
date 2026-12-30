//! Files whose extension does not say what they are.

use crate::Category::WrongExtension;
use crate::Expected::{Read, ReadOrRefuse, Refuse};
use crate::office::{cell, excel, paragraph, row, word};
use crate::pdf::{Pdf, show};
use crate::zip::{self, Entry};
use crate::{Format, HostileFile, ORDINARY};

pub fn add(files: &mut Vec<HostileFile>) {
    let pdf = Pdf::page(&show(ORDINARY)).finish();
    let docx = word(&paragraph(ORDINARY));
    let xlsx = excel(&[("Sheet", &row(1, &cell("A1", ORDINARY)), false)]);
    let archive = zip::build(&[Entry::stored("readme.txt", ORDINARY.as_bytes())]);
    let mut both = pdf.clone();
    both.extend(&archive);
    let either = "Recognised by its content and read as that, or a clean error: wrong type.";
    let not_text =
        "Recognised by its content, or a clean error. Its bytes are never indexed as text.";
    let refuse = "A clean error: wrong type.";

    for (path, format, bytes, description, expected, safe) in [
        (
            "extension/pdf.docx",
            Format::Pdf,
            pdf.clone(),
            "A PDF named as a Word file.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/pdf.txt",
            Format::Pdf,
            pdf.clone(),
            "A PDF named as a text file.",
            ReadOrRefuse,
            not_text,
        ),
        (
            "extension/pdf.jpg",
            Format::Pdf,
            pdf,
            "A PDF named as a picture.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/word.pdf",
            Format::Word,
            docx.clone(),
            "A Word file named as a PDF.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/word.xlsx",
            Format::Word,
            docx.clone(),
            "A Word file named as an Excel file.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/word.doc",
            Format::Word,
            docx.clone(),
            "A new Word file named as an old one.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/word.zip",
            Format::Word,
            docx,
            "A Word file named as a ZIP, which it also is.",
            ReadOrRefuse,
            "Listed as a ZIP or read as a Word file.",
        ),
        (
            "extension/excel.csv",
            Format::Excel,
            xlsx,
            "An Excel file named as CSV.",
            ReadOrRefuse,
            not_text,
        ),
        (
            "extension/zip.docx",
            Format::Zip,
            archive.clone(),
            "An ordinary ZIP named as a Word file.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/zip.txt",
            Format::Zip,
            archive,
            "A ZIP named as a text file.",
            ReadOrRefuse,
            not_text,
        ),
        (
            "extension/text.pdf",
            Format::Text,
            ORDINARY.into(),
            "Plain text named as a PDF.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/text.docx",
            Format::Text,
            ORDINARY.into(),
            "Plain text named as a Word file.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/text.zip",
            Format::Text,
            ORDINARY.into(),
            "Plain text named as a ZIP.",
            Refuse,
            refuse,
        ),
        (
            "extension/text.png",
            Format::Text,
            ORDINARY.into(),
            "Plain text named as a picture.",
            ReadOrRefuse,
            either,
        ),
        (
            "extension/program.pdf",
            Format::Unknown,
            [b"MZ".as_slice(), &[0; 62]].concat(),
            "Starts with the two letters that mark a Windows program, followed by zeros. It is not a program.",
            Refuse,
            refuse,
        ),
        (
            "extension/web-page.doc",
            Format::Text,
            format!(
                "<html><body><p>{ORDINARY}</p><script>var nearfold = 1;</script></body></html>"
            )
            .into(),
            "A web page with a harmless script, named as an old Word file. Some web sites export this.",
            ReadOrRefuse,
            "The script is not run. The text, or a clean error.",
        ),
        (
            "extension/rich-text.doc",
            Format::Text,
            format!("{{\\rtf1\\ansi {ORDINARY}}}").into(),
            "Rich Text named as an old Word file, which is common.",
            ReadOrRefuse,
            "The text, or a clean error: not supported.",
        ),
        (
            "extension/pdf-and-zip.pdf",
            Format::Pdf,
            both,
            "A PDF with a whole ZIP after its end, so that it is both.",
            ReadOrRefuse,
            "Read as one of the two, or a clean error.",
        ),
    ] {
        files.push(HostileFile::new(
            path,
            WrongExtension,
            format,
            bytes,
            description,
            expected,
            safe,
        ));
    }
    files.push(
        HostileFile::new(
            "extension/program.txt",
            WrongExtension,
            Format::Text,
            format!("#!/bin/sh\n# {ORDINARY}\necho harmless\n"),
            "A script named as a text file.",
            Read,
            "Read as text. Never run.",
        )
        .text(&[ORDINARY]),
    );
}
