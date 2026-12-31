//! Reports (KNW-08): a list of files, the person's notes, and points that each name their source. The
//! parts here need no AI model; points that a model wrote can be handed in, and are refused without a
//! source. No file of the person is opened.

mod gather;
mod markdown;
mod pdf;
mod word;

pub use gather::{Include, Point, from_files, from_group};
pub use nearfold_export::Overwrite;

use std::io::Write;
use std::path::Path;

/// What goes on paper. Build it with `from_group` or `from_files`.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub title: String,
    pub made_ns: i64,
    pub points: Vec<SourcedPoint>,
    /// Numbered from 1, in the order of first use.
    pub sources: Vec<Source>,
    /// `None` when the file list was not asked for.
    pub files: Option<Vec<ReportFile>>,
    pub notes: Vec<Note>,
    /// Chosen files that are not in the index (any more). The report says so.
    pub left_out: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourcedPoint {
    pub text: String,
    /// Numbers of `Report::sources`, counted from 1. Never empty.
    pub sources: Vec<usize>,
}

/// One passage of one file, as the index holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub passage: i64,
    pub file: String,
    pub folder: String,
    /// Such as "page 3" or "sheet Costs".
    pub place: String,
    pub quote: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportFile {
    pub name: String,
    pub folder: String,
    pub bytes: i64,
    pub modified_ns: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub file: String,
    pub text: String,
}

#[derive(Debug)]
pub enum Error {
    /// The tag or collection is not there (any more).
    NotFound,
    /// A point came without a source. A report never holds a claim that cannot be traced.
    NoSource,
    /// A source is no longer in the index, for example because the file changed. Make the summary again.
    StaleSource,
    Database(rusqlite::Error),
    Save(nearfold_export::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("That tag or collection is no longer there."),
            Self::NoSource => f.write_str("A point has no source, so the report was not made."),
            Self::StaleSource => f.write_str("A source changed. Make the summary again."),
            Self::Database(_) => f.write_str("The index could not be read."),
            Self::Save(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            Self::Save(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

impl From<nearfold_export::Error> for Error {
    fn from(error: nearfold_export::Error) -> Self {
        Self::Save(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Word,
    Pdf,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Word => "docx",
            Self::Pdf => "pdf",
        }
    }
}

/// How many letters of the report the fonts of a PDF do not have. They are drawn as empty boxes there. The
/// other formats keep every letter.
pub fn unprintable(report: &Report, format: Format) -> usize {
    match format {
        Format::Pdf => pdf::unprintable(report),
        Format::Markdown | Format::Word => 0,
    }
}

/// The report as the bytes of a file.
pub fn render(report: &Report, format: Format) -> Result<Vec<u8>> {
    match format {
        Format::Markdown => Ok(markdown::write(report).into_bytes()),
        Format::Word => word::write(report).map_err(|error| Error::Save(error.into())),
        Format::Pdf => pdf::write(report).map_err(|error| Error::Save(error.into())),
    }
}

/// Writes the report to a place that the person chose, with the rules of `nearfold_export::save_file`.
pub fn save(
    report: &Report,
    format: Format,
    path: &Path,
    data_folder: &Path,
    overwrite: Overwrite,
) -> Result<()> {
    let bytes = render(report, format)?;
    nearfold_export::save_file(path, format.extension(), data_folder, overwrite, |file| {
        Ok(file.write_all(&bytes)?)
    })?;
    Ok(())
}

/// The report as blocks, so that every format holds the same things in the same order.
enum Block {
    Title(String),
    Heading(&'static str),
    Text(String),
    Bullet(String),
    /// Head and rows.
    Table([&'static str; 4], Vec<[String; 4]>),
}

fn blocks(report: &Report) -> Vec<Block> {
    let date = |ns| nearfold_export::utc(ns)[..10].to_owned();
    let mut blocks = vec![
        Block::Title(report.title.clone()),
        Block::Text(format!(
            "Made with Nearfold on {} (UTC). File details are as of the last scan.",
            date(report.made_ns)
        )),
    ];
    if report.left_out > 0 {
        blocks.push(Block::Text(format!(
            "Chosen files left out because they are no longer in the index: {}.",
            report.left_out
        )));
    }
    if !report.points.is_empty() {
        blocks.push(Block::Heading("Summary"));
        for point in &report.points {
            let marks: String = point.sources.iter().map(|n| format!(" [{n}]")).collect();
            blocks.push(Block::Bullet(format!("{}{marks}", point.text)));
        }
        blocks.push(Block::Heading("Sources"));
        for (number, source) in (1..).zip(&report.sources) {
            blocks.push(Block::Text(format!(
                "[{number}] {}, {} ({})",
                source.file, source.place, source.folder
            )));
            blocks.push(Block::Text(format!("\u{201c}{}\u{201d}", source.quote)));
        }
    }
    if let Some(files) = &report.files {
        blocks.push(Block::Heading("Files"));
        if files.is_empty() {
            blocks.push(Block::Text("No files.".into()));
        } else {
            let rows = files
                .iter()
                .map(|file| {
                    [
                        file.name.clone(),
                        file.folder.clone(),
                        size(file.bytes),
                        file.modified_ns.map_or_else(|| "unknown".into(), date),
                    ]
                })
                .collect();
            blocks.push(Block::Table(["File", "Folder", "Size", "Changed"], rows));
        }
    }
    if !report.notes.is_empty() {
        blocks.push(Block::Heading("Notes"));
        for note in &report.notes {
            blocks.push(Block::Bullet(format!("{}: {}", note.file, note.text)));
        }
    }
    blocks
}

/// As the app writes sizes.
fn size(bytes: i64) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    let units = ["KB", "MB", "GB", "TB"];
    while value >= 1023.95 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", units[unit])
}

/// Signs that could hide or reorder what is written, or that a Word file cannot hold. Ends of lines stay.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|&sign| {
            sign == '\n'
                || sign == '\t'
                || !(sign.is_control()
                    || matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{fffe}' | '\u{ffff}'))
        })
        .collect()
}
