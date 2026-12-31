//! Collects what a report holds from the index.

use crate::{Error, Note, Report, ReportFile, Result, Source, SourcedPoint};
use rusqlite::{Connection, OptionalExtension};

/// A quote is there to recognise the place, not to copy the document.
const QUOTE_SIGNS: usize = 300;

/// What the person ticked.
#[derive(Debug, Clone, Default)]
pub struct Include {
    pub files: bool,
    pub notes: bool,
    /// The summary, if there is one. Empty without a model.
    pub points: Vec<Point>,
}

/// One claim and the passages (numbers of `passages` rows) that it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub text: String,
    pub passages: Vec<i64>,
}

/// A report on a tag or a collection, by its number in `file_groups`.
pub fn from_group(
    index: &Connection,
    group: i64,
    include: &Include,
    now_ns: i64,
) -> Result<Report> {
    let moment = index.unchecked_transaction()?;
    let title: String = moment
        .query_row(
            "SELECT name FROM file_groups WHERE id = ?1",
            [group],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound)?;
    let files = moment
        .prepare(
            "SELECT m.file_id FROM group_files g JOIN marked_files m ON m.id = g.marked_id
             WHERE g.group_id = ?1 ORDER BY m.name COLLATE NOCASE, m.id",
        )?
        .query_map([group], |row| row.get::<_, Option<i64>>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    build(&moment, title, &files, include, now_ns)
}

/// A report on chosen files, by their numbers in `files`, in the order given.
pub fn from_files(
    index: &Connection,
    title: &str,
    files: &[i64],
    include: &Include,
    now_ns: i64,
) -> Result<Report> {
    let moment = index.unchecked_transaction()?;
    let files: Vec<Option<i64>> = files.iter().map(|&file| Some(file)).collect();
    build(&moment, title.to_owned(), &files, include, now_ns)
}

fn build(
    index: &Connection,
    title: String,
    chosen: &[Option<i64>],
    include: &Include,
    now_ns: i64,
) -> Result<Report> {
    let mut files = Vec::new();
    let mut notes = Vec::new();
    let mut left_out = 0;
    let mut select = index.prepare(
        "SELECT f.name, r.path, d.rel_path, f.size, f.modified_ns,
                (SELECT note FROM marked_files m WHERE m.file_id = f.id)
         FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
         WHERE f.id = ?1 AND f.missing_ns IS NULL",
    )?;
    for &file in chosen {
        let found = match file {
            Some(file) => select
                .query_row([file], |row| {
                    Ok((
                        ReportFile {
                            name: row.get(0)?,
                            folder: folder(&row.get::<_, String>(1)?, &row.get::<_, String>(2)?),
                            bytes: row.get(3)?,
                            modified_ns: row.get(4)?,
                        },
                        row.get::<_, Option<String>>(5)?,
                    ))
                })
                .optional()?,
            None => None,
        };
        let Some((file, note)) = found else {
            left_out += 1;
            continue;
        };
        if let Some(text) = note.filter(|_| include.notes) {
            notes.push(Note {
                file: file.name.clone(),
                text,
            });
        }
        files.push(file);
    }
    let (points, sources) = cite(index, &include.points)?;
    Ok(Report {
        title,
        made_ns: now_ns,
        points,
        sources,
        files: include.files.then_some(files),
        notes,
        left_out,
    })
}

fn cite(index: &Connection, points: &[Point]) -> Result<(Vec<SourcedPoint>, Vec<Source>)> {
    let mut sources: Vec<Source> = Vec::new();
    let mut cited = Vec::new();
    for point in points {
        if point.passages.is_empty() || point.text.trim().is_empty() {
            return Err(Error::NoSource);
        }
        let mut numbers = Vec::new();
        for &passage in &point.passages {
            let known = sources.iter().position(|source| source.passage == passage);
            let number = match known {
                Some(place) => place + 1,
                None => {
                    sources.push(source(index, passage)?);
                    sources.len()
                }
            };
            if !numbers.contains(&number) {
                numbers.push(number);
            }
        }
        cited.push(SourcedPoint {
            text: point.text.clone(),
            sources: numbers,
        });
    }
    Ok((cited, sources))
}

fn source(index: &Connection, passage: i64) -> Result<Source> {
    index
        .query_row(
            "SELECT f.name, r.path, d.rel_path, p.kind, p.number, p.label, p.text
             FROM passages p JOIN files f ON f.id = p.file_id
             JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
             WHERE p.id = ?1 AND f.missing_ns IS NULL",
            [passage],
            |row| {
                let kind: String = row.get(3)?;
                let number: Option<i64> = row.get(4)?;
                let label: Option<String> = row.get(5)?;
                let mut place = match number {
                    Some(second) if kind == "time" => {
                        format!("at {}:{:02}", second / 60, second % 60)
                    }
                    Some(number) => format!("{kind} {number}"),
                    None => kind,
                };
                if let Some(label) = label.filter(|label| !label.is_empty()) {
                    place = format!("{place}, {label}");
                }
                let text: String = row.get(6)?;
                Ok(Source {
                    passage,
                    file: row.get(0)?,
                    folder: folder(&row.get::<_, String>(1)?, &row.get::<_, String>(2)?),
                    place,
                    quote: quote(&text),
                })
            },
        )
        .optional()?
        .ok_or(Error::StaleSource)
}

fn quote(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(QUOTE_SIGNS) {
        Some((end, _)) => format!("{}\u{2026}", &line[..end]),
        None => line,
    }
}

fn folder(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        return root.to_owned();
    }
    let separator = std::path::MAIN_SEPARATOR;
    format!(
        "{}{separator}{}",
        root.trim_end_matches(separator),
        relative.replace('/', &separator.to_string())
    )
}
