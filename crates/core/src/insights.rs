//! Joins `neofile-storage-insights` to the index: the space map, the storage history and suggestions. All of
//! it only reads the index; the history has a small file of its own beside it.

use crate::error::{Error, ErrorCode, Result};
use crate::platform;
use crate::rebuild;
use crate::types::{FolderGrowth, Page, StorageHistory, StorageMonth, SuggestionEntry};
use neofile_storage_insights as storage;
use neofile_storage_insights::cleanup::{self, Kind, Suggestion};
use neofile_storage_insights::history::History;
use neofile_storage_insights::map::{self, Level, SpaceMap};
use rusqlite::Connection;
use std::path::Path;

pub const FILES: &[&str] = &["history.db-journal", "history.db"];
const FILE: &str = "history.db";

/// The most boxes that can still be told apart.
const BOXES: usize = 30;
/// The interface draws the map with these proportions, whatever its size.
const MAP: (f64, f64) = (220.0, 100.0);
const GROWTH_NS: i64 = 30 * 86_400 * 1_000_000_000;

/// For what was read from the index.
impl From<storage::Error> for Error {
    fn from(error: storage::Error) -> Self {
        let message = error.to_string();
        match error {
            storage::Error::Database(error) => error.into(),
            storage::Error::NotFound => Self::new(ErrorCode::NotFound, message),
            storage::Error::NewerHistory => Self::new(ErrorCode::Unavailable, message),
        }
    }
}

/// For the history file. Damage there does not mean that the index is damaged.
fn about_history(error: storage::Error) -> Error {
    match error {
        storage::Error::NewerHistory => error.into(),
        _ => Error::new(
            ErrorCode::Unavailable,
            "The storage history could not be read. Deleting it starts a new one.",
        ),
    }
}

pub fn space_map(index: &Connection, level: Level, skip: usize) -> Result<SpaceMap> {
    let (width, height) = MAP;
    Ok(map::space_map_from(
        index,
        level,
        skip,
        width,
        height,
        BOXES,
        platform::now_ns(),
    )?)
}

pub fn suggestions(index: &Connection) -> Result<Vec<Suggestion>> {
    Ok(cleanup::suggestions(index, platform::now_ns())?)
}

pub fn entries(index: &Connection, kind: Kind, start: usize) -> Result<Page<SuggestionEntry>> {
    let page = cleanup::preview(index, kind, start, platform::now_ns())?;
    Ok(Page {
        items: page
            .entries
            .into_iter()
            .map(|entry| SuggestionEntry {
                id: entry.id,
                name: entry.name,
                display_folder: entry.folder,
                files: entry.files,
                bytes: entry.bytes,
                modified_ms: entry.modified_ns.map(to_ms),
            })
            .collect(),
        next_cursor: page.next.map(|next| next.to_string()),
    })
}

/// Measures the folders whose scan has just ended, and forgets those that are no longer in the index.
pub fn record(data: &Path, index: &Connection) -> Result<()> {
    History::open(&data.join(FILE))
        .and_then(|mut history| history.record(index))
        .map_err(about_history)?;
    Ok(())
}

pub fn history(data: &Path) -> Result<StorageHistory> {
    if !data.join(FILE).exists() {
        return Ok(StorageHistory {
            months: Vec::new(),
            folders: Vec::new(),
        });
    }
    read(data).map_err(about_history)
}

fn read(data: &Path) -> storage::Result<StorageHistory> {
    let history = History::open(&data.join(FILE))?;
    let months = history
        .by_month()?
        .into_iter()
        .map(|month| StorageMonth {
            year: month.year,
            month: month.month,
            files: month.files,
            bytes: month.bytes,
            complete: month.folders_measured == month.folders_known,
        })
        .collect();
    let from = platform::now_ns() - GROWTH_NS;
    let mut folders = Vec::new();
    for display_path in history.folders()? {
        let Some(change) = history.change_since(&display_path, from)? else {
            continue;
        };
        folders.push(FolderGrowth {
            display_path,
            from_ms: to_ms(change.from_ns),
            to_ms: to_ms(change.to_ns),
            files: change.files,
            bytes: change.bytes,
            most: change
                .by_type
                .into_iter()
                .filter(|(_, bytes)| *bytes != 0)
                .max_by_key(|(_, bytes)| bytes.unsigned_abs()),
        });
    }
    Ok(StorageHistory { months, folders })
}

/// Removes the file itself, which also helps when it is damaged.
pub fn forget(data: &Path) -> Result<()> {
    rebuild::remove(data, FILES).map_err(|_| {
        Error::new(
            ErrorCode::Unavailable,
            "The storage history could not be deleted because another program is using it.",
        )
    })
}

fn to_ms(ns: i64) -> i64 {
    ns.div_euclid(1_000_000)
}
