//! Joins `nearfold-export` and `nearfold-reports` to the index: files that the person asks for, at a place that
//! they chose in the system's dialog.

use crate::error::{Error, ErrorCode, Result};
use crate::organise;
use crate::platform;
use crate::types::{ExportChoices, ReportFormat};
use nearfold_export::{self as export, Choices, Overwrite};
use nearfold_reports::{self as reports, Format, Include};
use rusqlite::{Connection, InterruptHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// A way to stop an export that runs.
pub struct Stop {
    asked: AtomicBool,
    index: InterruptHandle,
}

impl Stop {
    pub fn new(index: &Connection) -> Self {
        Self {
            asked: AtomicBool::new(false),
            index: index.get_interrupt_handle(),
        }
    }

    pub fn ask(&self) {
        self.asked.store(true, Ordering::Release);
        // Sorting a long list takes a while before the first line comes.
        self.index.interrupt();
    }
}

impl From<ReportFormat> for Format {
    fn from(format: ReportFormat) -> Self {
        match format {
            ReportFormat::Word => Self::Word,
            ReportFormat::Markdown => Self::Markdown,
            ReportFormat::Pdf => Self::Pdf,
        }
    }
}

impl From<export::Error> for Error {
    fn from(error: export::Error) -> Self {
        let message = error.to_string();
        let code = match error {
            export::Error::Database(error) => return error.into(),
            export::Error::Exists | export::Error::Refused(_) => ErrorCode::NotAllowed,
            export::Error::Nothing | export::Error::Cancelled => ErrorCode::InvalidInput,
            export::Error::Write(_) => ErrorCode::Unavailable,
        };
        Self::new(code, message)
    }
}

impl From<reports::Error> for Error {
    fn from(error: reports::Error) -> Self {
        let message = error.to_string();
        let code = match error {
            reports::Error::Database(error) => return error.into(),
            reports::Error::Save(error) => return error.into(),
            reports::Error::NotFound => ErrorCode::NotFound,
            reports::Error::NoSource | reports::Error::StaleSource => ErrorCode::Unavailable,
        };
        Self::new(code, message)
    }
}

/// The dialog has asked about a file that is there now. One that appears after this was never asked about,
/// so it is not replaced.
pub fn overwrite(path: &Path) -> Overwrite {
    if path.symlink_metadata().is_ok() {
        Overwrite::Replace
    } else {
        Overwrite::Refuse
    }
}

pub fn check_ending(path: &Path, extension: &str) -> Result<()> {
    if path
        .extension()
        .is_some_and(|given| given.eq_ignore_ascii_case(extension))
    {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::NotAllowed,
        format!("Choose a file name that ends in .{extension}."),
    ))
}

/// Returns false when it was stopped. Nothing is left behind then.
pub fn data(
    index: &Connection,
    stop: &Stop,
    choices: ExportChoices,
    path: &Path,
    data: &Path,
) -> Result<bool> {
    check_ending(path, "zip")?;
    let overwrite = overwrite(path);
    let changes = if choices.activity {
        organise::journal(data)?
    } else {
        None
    };
    let choices = Choices {
        files: choices.files,
        text: choices.text,
        activity: choices.activity,
        marks: choices.marks,
        settings: choices.settings,
    };
    let done = export::export(
        index,
        changes.as_ref(),
        choices,
        path,
        data,
        overwrite,
        &stop.asked,
    );
    match done {
        Ok(_) => Ok(true),
        Err(_) if stop.asked.load(Ordering::Acquire) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// A report on a tag or a collection. It has no summary: there is none to include yet. Returns how many
/// letters the fonts of a PDF do not have.
pub fn report(
    index: &Connection,
    group: i64,
    files: bool,
    notes: bool,
    format: ReportFormat,
    path: &Path,
    data: &Path,
) -> Result<usize> {
    if !files && !notes {
        return Err(Error::invalid("Choose what to include."));
    }
    let format = Format::from(format);
    check_ending(path, format.extension())?;
    let overwrite = overwrite(path);
    let include = Include {
        files,
        notes,
        points: Vec::new(),
    };
    let report = reports::from_group(index, group, &include, platform::now_ns())?;
    reports::save(&report, format, path, data, overwrite)?;
    Ok(reports::unprintable(&report, format))
}
