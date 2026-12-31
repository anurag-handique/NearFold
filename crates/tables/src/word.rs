//! Tables in the main text of a Word file.

use crate::guard::{Guard, Result, Source};
use crate::out::short;
use crate::package::Package;
use crate::table::{Limits, MAX_COLUMNS, Out, Place, Table};
use crate::types::Reason;
use crate::xml::{Node, Xml};
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    guard: &Guard<'_>,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut package = Package::open(source, &limits.file, guard)?;
    let main = package.main_part("document")?;
    tables(package.xml(&main)?.ok_or(Reason::Damaged)?, out)
}

/// A table being read. They nest.
#[derive(Default)]
struct Open {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    /// Paragraphs of the current cell.
    cell: String,
    /// Columns that the current cell covers.
    span: usize,
    /// The cell only continues the one above it.
    continues: bool,
    deleted_row: bool,
    /// A cell or row is open, so text belongs to it.
    in_cell: bool,
    paragraph: u64,
    merged: bool,
    nested: bool,
}

impl Open {
    fn end_cell(&mut self) {
        let text = std::mem::take(&mut self.cell);
        let text = if self.continues { "" } else { text.trim() };
        if self.row.len() < MAX_COLUMNS {
            self.row.push(text.to_owned());
            // Blanks for the other columns that it covers.
            let width = (self.row.len() + self.span.max(1) - 1).min(MAX_COLUMNS);
            self.row.resize(width, String::new());
        }
        self.in_cell = false;
    }

    fn end_row(&mut self) {
        let row = std::mem::take(&mut self.row);
        if !std::mem::take(&mut self.deleted_row) {
            self.rows.push(row);
        }
    }

    fn add(&mut self, text: &str) {
        if !text.is_empty() {
            if !self.cell.is_empty() {
                self.cell.push('\n');
            }
            self.cell.push_str(text);
        }
    }

    /// Everything as the text of one cell of the table around it.
    fn flatten(self) -> String {
        let rows = self.rows.into_iter().map(|row| {
            let cells: Vec<_> = row.into_iter().filter(|cell| !cell.is_empty()).collect();
            cells.join(" ")
        });
        let rows: Vec<_> = rows.filter(|row| !row.is_empty()).collect();
        rows.join("\n")
    }
}

fn tables(mut xml: Xml<'_>, out: &mut Out<'_>) -> Result<()> {
    let mut open: Vec<Open> = Vec::new();
    // They nest too, because a text box sits inside a paragraph.
    let mut paragraphs: Vec<String> = Vec::new();
    let mut paragraph = 0;
    let mut above = None;
    let mut number = 0;
    let mut in_text = false;
    // What the open tables hold, so that it stays within the limits before it is handed over.
    let (mut cells, mut bytes) = (0, 0);
    loop {
        let too_much = cells > out.cells_left() || bytes > out.bytes_left();
        if too_much {
            // Close what is open, and hand over what was read.
            while let Some(mut table) = open.pop() {
                table.end_cell();
                table.end_row();
                if let Some(outer) = open.last_mut() {
                    outer.nested = true;
                    outer.add(&table.flatten());
                } else {
                    number += 1;
                    return finish(table, number, above, true, out);
                }
            }
        }
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "tbl" => {
                    if open.is_empty() {
                        (cells, bytes) = (0, 0);
                    }
                    open.push(Open {
                        paragraph: paragraph + 1,
                        ..Open::default()
                    });
                }
                "tr" => cells += 1,
                "tc" => {
                    if let Some(table) = open.last_mut() {
                        table.cell.clear();
                        (table.span, table.continues, table.in_cell) = (1, false, true);
                    }
                }
                "gridSpan" => {
                    if let Some(table) = open.last_mut() {
                        let span = tag.get("val").and_then(|span| span.parse().ok());
                        table.span = span.unwrap_or(1).clamp(1, MAX_COLUMNS);
                        table.merged |= table.span > 1;
                    }
                }
                "vMerge" => {
                    if let Some(table) = open.last_mut() {
                        table.continues = tag.get("val").as_deref() != Some("restart");
                        table.merged = true;
                    }
                }
                // Columns left free at the start of a row.
                "gridBefore" => {
                    if let Some(table) = open.last_mut() {
                        let free = tag.get("val").and_then(|free| free.parse().ok());
                        let free: usize = free.unwrap_or(0).min(MAX_COLUMNS);
                        table.row.resize(free, String::new());
                        cells += free;
                    }
                }
                "p" => {
                    paragraph += 1;
                    paragraphs.push(String::new());
                }
                "t" => in_text = true,
                "tab" | "ptab" | "br" | "cr" | "noBreakHyphen" => {
                    if let Some(text) = paragraphs.last_mut() {
                        text.push(match tag.name() {
                            "tab" | "ptab" => '\t',
                            "noBreakHyphen" => '-',
                            _ => '\n',
                        });
                    }
                }
                "del" => {
                    // In the settings of a row, this marks the row itself as deleted.
                    if let Some(table) = open.last_mut().filter(|table| !table.in_cell) {
                        table.deleted_row = true;
                    }
                    xml.skip()?;
                }
                // Settings, text that is no longer in the document, field codes, and the second copy that
                // is kept for old programs.
                "moveFrom" | "delText" | "instrText" | "pPr" | "rPr" | "sectPr" | "tblPr"
                | "tblGrid" | "tblPrEx" | "tcPrChange" | "trPrChange" | "Fallback" => xml.skip()?,
                _ => {}
            },
            Node::Text(text) if in_text => {
                if let Some(paragraph) = paragraphs.last_mut() {
                    bytes += text.len();
                    // Outside tables only the start of a paragraph is of use.
                    if !open.is_empty() || paragraph.len() < 1000 {
                        paragraph.push_str(&text);
                    }
                }
            }
            Node::Text(_) => {}
            Node::Close(name) => match name.as_str() {
                "t" => in_text = false,
                "p" => {
                    let text = paragraphs.pop().unwrap_or_default();
                    let text = text.trim();
                    if let Some(table) = open.last_mut() {
                        table.add(text);
                    } else {
                        bytes = 0;
                        if !text.is_empty() {
                            above = Some(short(text));
                        }
                    }
                }
                "tc" => {
                    if let Some(table) = open.last_mut() {
                        cells += table.span;
                        table.end_cell();
                    }
                }
                "tr" => {
                    if let Some(table) = open.last_mut() {
                        table.end_row();
                    }
                }
                "tbl" => {
                    let Some(table) = open.pop() else { continue };
                    if let Some(outer) = open.last_mut() {
                        outer.nested = true;
                        outer.add(&table.flatten());
                    } else {
                        number += 1;
                        finish(table, number, above.clone(), false, out)?;
                        (cells, bytes) = (0, 0);
                    }
                }
                _ => {}
            },
            Node::End => return Ok(()),
        }
    }
}

fn finish(
    table: Open,
    number: u64,
    after: Option<String>,
    truncated: bool,
    out: &mut Out<'_>,
) -> Result<()> {
    out.table(Table {
        place: Place::Document {
            number,
            paragraph: table.paragraph,
            after,
        },
        columns: 0,
        rows: table.rows,
        merged: table.merged,
        nested: table.nested,
        uncalculated: 0,
        truncated,
        doubt: None,
    })
}
