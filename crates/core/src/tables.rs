//! The tables of one document, shown and saved as CSV. They are read again each time, in the same separate
//! process that reads documents, and nothing is kept in the index.

use crate::copies::Peek;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode, Result};
use crate::export::{check_ending, overwrite};
use crate::scanner::lock;
use crate::texts::{CANCELLED, DocumentReader, clean};
use nearfold_export::save_file;
use nearfold_tables::{Doubt, Table};
use serde::Serialize;
use std::cmp::Ordering;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::Relaxed;

/// What is shown of a file. An export has all of its table.
const TABLES: usize = 200;
const ROWS: usize = 50;
const COLUMNS: usize = 20;
const CELL: usize = 200;

/// Part of a table, as a [`DocumentReader`] hands it over.
pub enum TablePart {
    /// The next table, without its rows.
    Start(Table),
    Rows(Vec<Vec<String>>),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableList {
    /// Why the tables could not be read: a fixed word such as `damaged`. There are none then.
    pub problem: Option<String>,
    pub tables: Vec<TableView>,
    /// False when a limit was reached or part of the file could not be read.
    pub complete: bool,
}

/// The start of one table. Everything in it is plain text from the document.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableView {
    /// Counted from 1 in the file.
    pub number: usize,
    /// Such as `Sheet "Costs", A1:C9`.
    pub place: String,
    pub rows: usize,
    pub columns: usize,
    /// The first rows, each as wide as what is shown of the table.
    pub start: Vec<Vec<String>>,
    pub merged: bool,
    pub nested: bool,
    /// Formulas without a saved result, which are blank here.
    pub uncalculated: u64,
    pub truncated: bool,
    /// Why a table from a PDF may be wrong: `gaps`, `uneven` or `letters`.
    pub doubt: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableExport {
    /// Cells that got a `'` in front, because a spreadsheet would have run them as a formula.
    pub guarded: u64,
}

impl Engine {
    /// The tables of a Word, Excel, CSV or PDF file, with the start of each.
    pub fn list_tables(&self, id: i64) -> Result<TableList> {
        let _one = lock(&self.tables);
        let (reader, peek, name) = self.table_source(id)?;
        let mut found = TableList::default();
        let mut more = false;
        let read = read(
            &*reader,
            &peek,
            &name,
            &AtomicBool::new(false),
            &mut |part| match part {
                TablePart::Start(_) if found.tables.len() == TABLES => more = true,
                TablePart::Start(table) => found.tables.push(TableView {
                    number: found.tables.len() + 1,
                    place: clean(&table.place.to_string()).replace(char::is_whitespace, " "),
                    rows: 0,
                    columns: table.columns,
                    start: Vec::new(),
                    merged: table.merged,
                    nested: table.nested,
                    uncalculated: table.uncalculated,
                    truncated: table.truncated,
                    doubt: table.doubt.map(|doubt| match doubt {
                        Doubt::Gaps => "gaps",
                        Doubt::Uneven => "uneven",
                        Doubt::Letters => "letters",
                    }),
                }),
                TablePart::Rows(rows) => {
                    if let Some(table) = found.tables.last_mut().filter(|_| !more) {
                        table.rows += rows.len();
                        let left = ROWS - table.start.len();
                        let width = table.columns.min(COLUMNS);
                        table
                            .start
                            .extend(rows.iter().take(left).map(|row| shown(row, width)));
                    }
                }
            },
        );
        Ok(match read {
            Ok(complete) => TableList {
                complete: complete && !more,
                ..found
            },
            Err(problem) => TableList {
                problem: Some(problem.to_owned()),
                ..TableList::default()
            },
        })
    }

    /// Saves one table as CSV, with a last line that says where it is from. The path comes from the system's
    /// dialog, never from the interface.
    pub fn export_table(&self, id: i64, number: usize, path: &Path) -> Result<TableExport> {
        check_ending(path, "csv")?;
        let overwrite = overwrite(path);
        let _one = lock(&self.tables);
        let (reader, peek, name) = self.table_source(id)?;
        let mut at = 0;
        let mut wanted: Option<Table> = None;
        let enough = AtomicBool::new(false);
        let done = read(&*reader, &peek, &name, &enough, &mut |part| match part {
            TablePart::Start(table) => {
                at += 1;
                match at.cmp(&number) {
                    Ordering::Less => {}
                    Ordering::Equal => wanted = Some(table),
                    // The rest of a long document is not needed.
                    Ordering::Greater => enough.store(true, Relaxed),
                }
            }
            TablePart::Rows(rows) if at == number => {
                if let Some(table) = &mut wanted {
                    table.rows.extend(rows);
                }
            }
            TablePart::Rows(_) => {}
        });
        if done.is_err() && done != Err(CANCELLED) {
            return Err(Error::new(
                ErrorCode::Unavailable,
                "The file could not be read any more. Scan its folder, then try again.",
            ));
        }
        let table = wanted.ok_or_else(|| {
            Error::new(ErrorCode::NotFound, "That table is no longer in the file.")
        })?;
        let written = save_file(path, "csv", self.data(), overwrite, |file| {
            let mut out = BufWriter::new(file);
            let export = table.write_csv(&name, &mut out)?;
            out.flush()?;
            Ok(export)
        })?;
        Ok(TableExport {
            guarded: written.guarded,
        })
    }

    /// A name for the CSV file, to suggest in the dialog.
    pub fn table_file_name(&self, id: i64, number: usize) -> Result<String> {
        let (_, _, name) = self.table_source(id)?;
        let stem = Path::new(&name).file_stem().unwrap_or_default();
        Ok(format!("{} table {number}.csv", stem.to_string_lossy()))
    }

    fn table_source(&self, id: i64) -> Result<(Arc<dyn DocumentReader>, Peek, String)> {
        self.with(|index| {
            let name = index.get_file(id)?.file.name;
            let reader = index
                .documents()
                .filter(|reader| reader.has_tables(&name))
                .ok_or_else(|| Error::invalid("Tables cannot be read from this kind of file."))?;
            Ok((Arc::clone(reader), index.peek(id)?, name))
        })
    }
}

/// The index is free while the file is read. The reader has a time limit of its own.
fn read(
    reader: &dyn DocumentReader,
    peek: &Peek,
    name: &str,
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(TablePart),
) -> std::result::Result<bool, &'static str> {
    let file = peek.open()?;
    let complete = reader.tables(&file, name, cancel, sink);
    if !peek.unchanged(&file) {
        return Err("changed");
    }
    complete
}

/// As wide as `width`, without control characters and not too long to show.
fn shown(row: &[String], width: usize) -> Vec<String> {
    (0..width)
        .map(|column| {
            let cell = row.get(column).map_or("", String::as_str);
            let mut text: String = clean(cell).chars().take(CELL + 1).collect();
            if text.chars().count() > CELL {
                text.pop();
                text.push('…');
            }
            text
        })
        .collect()
}
