//! What goes into the ZIP file. One JSON object on each line, so that large lists need little memory and
//! a name can hold any sign. Nothing in it is run by a spreadsheet, as it could be in a CSV file.

use crate::save::{Overwrite, save_file};
use crate::time::utc;
use crate::{Error, Result};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// What the person ticked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choices {
    /// File names, sizes and dates.
    pub files: bool,
    /// The text read from documents.
    pub text: bool,
    /// Scans, what a scan skipped, files opened from Nearfold and files that it moved.
    pub activity: bool,
    /// Tags, collections, notes, bookmarks and saved searches.
    pub marks: bool,
    /// Approved folders, skip rules, private folders and settings.
    pub settings: bool,
}

/// How many lines went into each part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts(pub Vec<(&'static str, u64)>);

impl Counts {
    pub fn of(&self, name: &str) -> Option<u64> {
        self.0
            .iter()
            .find(|(part, _)| *part == name)
            .map(|(_, n)| *n)
    }
}

/// One part of the file: its name, and the query whose rows become its lines. A column whose name ends in
/// `_ns` is written as a time.
type Part = (&'static str, &'static str);

const FILES: &[Part] = &[(
    "files.jsonl",
    "SELECT r.path AS folder, d.rel_path AS place, f.name, f.name_raw AS name_bytes, f.size,
            f.modified_ns AS modified_ns, f.created_ns AS created_ns, f.content_type,
            f.full_hash AS blake3, iif(f.missing_ns IS NULL, NULL, 1) AS not_found_at_last_scan
     FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
     ORDER BY r.id, d.rel_path, f.name",
)];

const TEXT: &[Part] = &[(
    "text.jsonl",
    "SELECT r.path AS folder, d.rel_path AS place, f.name, p.inside AS inside_zip, p.kind,
            p.number, p.label, p.confidence, p.text
     FROM passages p JOIN files f ON f.id = p.file_id JOIN directories d ON d.id = f.dir_id
     JOIN scan_roots r ON r.id = d.root_id
     ORDER BY p.file_id, p.id",
)];

const ACTIVITY: &[Part] = &[
    (
        "scans.jsonl",
        "SELECT j.id AS scan, r.path AS folder, j.kind, j.state, j.files_seen, j.bytes_seen,
                j.errors AS skipped, j.started_ns, j.finished_ns
         FROM scan_jobs j JOIN scan_roots r ON r.id = j.root_id ORDER BY j.id",
    ),
    (
        "skipped.jsonl",
        "SELECT job_id AS scan, path, reason FROM scan_errors ORDER BY id",
    ),
    (
        "opened-files.jsonl",
        "SELECT r.path AS folder, d.rel_path AS place, f.name, o.opened_ns, o.opens
         FROM opened_files o JOIN files f ON f.id = o.file_id JOIN directories d ON d.id = f.dir_id
         JOIN scan_roots r ON r.id = d.root_id ORDER BY o.opened_ns",
    ),
];

/// From `changes.db`, which is there once the organiser was used.
const MOVES: &[Part] = &[(
    "moves.jsonl",
    "SELECT c.id AS change, c.kind AS sorted_by, c.root, c.folder, c.created_ns, i.from_path, i.to_path,
            i.size, i.state, i.reason
     FROM items i JOIN changes c ON c.id = i.change_id ORDER BY i.id",
)];

const MARKS: &[Part] = &[
    (
        "marked-files.jsonl",
        "SELECT m.id AS mark, m.root_path AS folder, m.rel_path AS place, m.name,
                m.bookmarked_ns, m.note, m.noted_ns, m.lost_ns AS not_found_since_ns
         FROM marked_files m ORDER BY m.id",
    ),
    (
        "tags-and-collections.jsonl",
        "SELECT g.kind, g.name, gf.marked_id AS mark, gf.added_ns
         FROM file_groups g LEFT JOIN group_files gf ON gf.group_id = g.id
         ORDER BY g.kind, g.name, gf.marked_id",
    ),
    (
        "saved-searches.jsonl",
        "SELECT s.name, s.search, r.path AS folder FROM saved_searches s
         LEFT JOIN scan_roots r ON r.id = s.root_id ORDER BY s.name",
    ),
];

const SETTINGS: &[Part] = &[
    (
        "folders.jsonl",
        "SELECT path AS folder, added_ns, last_scan_ns FROM scan_roots ORDER BY id",
    ),
    (
        "skip-rules.jsonl",
        "SELECT r.path AS folder, e.kind, e.pattern FROM exclusions e
         LEFT JOIN scan_roots r ON r.id = e.root_id ORDER BY e.id",
    ),
    (
        "private-folders.jsonl",
        "SELECT path AS folder FROM private_folders ORDER BY path",
    ),
    (
        "settings.jsonl",
        "SELECT key, value FROM app_settings ORDER BY key",
    ),
];

const ABOUT: &str = "Data exported from Nearfold.

This file is not encrypted. It can hold private file names, folder names, notes and text from your documents.

Each .jsonl file has one JSON object on each line. Times are in UTC. In files.jsonl and text.jsonl,
\"folder\" is an approved folder and \"place\" is the path below it, with / between names.
\"name_bytes\" is given, in hexadecimal, when a name is not valid Unicode.
settings.jsonl lists only what was changed; everything else has its usual value.
";

/// Writes the chosen data to the ZIP file `destination`. `changes` is the organiser's record of moves, if
/// there is one. `data_folder` is Nearfold's own folder. Call it away from the interface thread: it can
/// take a while, and `cancel` stops it. A stopped or failed export leaves no file behind.
pub fn export(
    index: &Connection,
    changes: Option<&Connection>,
    choices: Choices,
    destination: &Path,
    data_folder: &Path,
    overwrite: Overwrite,
    cancel: &AtomicBool,
) -> Result<Counts> {
    if choices == Choices::default() {
        return Err(Error::Nothing);
    }
    // One moment of each database, so that the parts fit together.
    let index = index.unchecked_transaction()?;
    let changes = changes.map(Connection::unchecked_transaction).transpose()?;

    let mut parts: Vec<(&Connection, Part)> = Vec::new();
    let mut choose = |chosen: bool, from: &'static [Part]| {
        if chosen {
            parts.extend(from.iter().map(|&part| (&*index, part)));
        }
    };
    choose(choices.files, FILES);
    choose(choices.text, TEXT);
    choose(choices.activity, ACTIVITY);
    choose(choices.marks, MARKS);
    choose(choices.settings, SETTINGS);
    if let Some(changes) = changes.as_ref().filter(|_| choices.activity) {
        parts.extend(MOVES.iter().map(|&part| (&**changes, part)));
    }

    save_file(destination, "zip", data_folder, overwrite, |file| {
        write_zip(file, &parts, cancel)
    })
}

fn write_zip(
    file: &mut File,
    parts: &[(&Connection, Part)],
    cancel: &AtomicBool,
) -> Result<Counts> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        // Text from many documents can pass 4 GB.
        .large_file(true);
    let mut zip = ZipWriter::new(BufWriter::new(file));
    zip.start_file("README.txt", options).map_err(broken)?;
    zip.write_all(ABOUT.as_bytes())?;

    let mut counts = Counts::default();
    for &(connection, (name, query)) in parts {
        zip.start_file(name, options).map_err(broken)?;
        let mut select = connection.prepare(query)?;
        let columns: Vec<String> = select.column_names().map(str::to_owned).collect();
        let mut rows = select.query([])?;
        let mut lines = 0;
        while let Some(row) = rows.next()? {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            serde_json::to_writer(&mut zip, &object(&columns, row)?)
                .map_err(|error| Error::Write(error.into()))?;
            zip.write_all(b"\n")?;
            lines += 1;
        }
        counts.0.push((name, lines));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    zip.finish().map_err(broken)?.flush()?;
    Ok(counts)
}

fn broken(error: zip::result::ZipError) -> Error {
    Error::Write(std::io::Error::other(error))
}

/// Empty values are left out.
fn object(columns: &[String], row: &Row) -> Result<Value> {
    let mut object = Map::new();
    for (place, column) in columns.iter().enumerate() {
        let (mut key, value) = (column.as_str(), row.get_ref(place)?);
        let value = match value {
            ValueRef::Null => continue,
            ValueRef::Integer(number) => match column.strip_suffix("_ns") {
                Some(name) => {
                    key = name;
                    json!(utc(number))
                }
                None => json!(number),
            },
            ValueRef::Real(number) => json!(number),
            ValueRef::Text(text) => json!(String::from_utf8_lossy(text)),
            ValueRef::Blob(bytes) => {
                json!(
                    bytes
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>()
                )
            }
        };
        object.insert(key.to_owned(), value);
    }
    Ok(Value::Object(object))
}
