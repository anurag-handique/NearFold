//! Folders with nothing in them. The index only suggests them: it does not hold what a scan leaves out,
//! such as hidden or skipped files, so each one is looked at on the disk before it is called empty.

use crate::error::{Error, Result};
use crate::opening::FolderPlace;
use crate::platform;
use crate::types::{EmptyFolder, Page};
use rusqlite::Connection;
use std::time::{Duration, Instant};

const PAGE: usize = 100;
/// A slow drive gives a shorter page, not a long wait.
const PATIENCE: Duration = Duration::from_secs(2);

pub struct Candidate {
    folder: EmptyFolder,
    place: FolderPlace,
}

/// Folders in which the index knows no file and no folder. The approved folders are not among them.
pub fn candidates(connection: &Connection, start: usize) -> Result<Vec<Candidate>> {
    let found: Vec<(i64, String, String)> = connection
        .prepare_cached(
            "SELECT d.id, r.path, d.rel_path
             FROM directories d JOIN scan_roots r ON r.id = d.root_id
             WHERE d.parent_id IS NOT NULL AND r.status <> 'unavailable'
                 AND NOT EXISTS (SELECT 1 FROM directories c WHERE c.parent_id = d.id)
                 AND NOT EXISTS
                     (SELECT 1 FROM files f WHERE f.dir_id = d.id AND f.missing_ns IS NULL)
             ORDER BY r.path, d.rel_path, d.id LIMIT 1000 OFFSET ?1",
        )?
        .query_map([start as i64], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    found
        .into_iter()
        .map(|(id, root, relative)| {
            Ok(Candidate {
                place: FolderPlace::load(connection, id)?,
                folder: EmptyFolder {
                    id,
                    display_path: platform::display_folder(&root, &relative),
                },
            })
        })
        .collect()
}

pub fn read_cursor(cursor: Option<&str>) -> Result<usize> {
    cursor
        .map_or(Ok(0), str::parse)
        .map_err(|_| Error::invalid("The next page could not be found."))
}

/// Keeps those that are empty on the disk now. Only lists the folders; no file is opened.
pub fn check(candidates: Vec<Candidate>, start: usize) -> Page<EmptyFolder> {
    let asked = Instant::now();
    let total = candidates.len();
    let mut items = Vec::new();
    let mut checked = 0;
    for candidate in candidates {
        if items.len() == PAGE || (checked > 0 && asked.elapsed() > PATIENCE) {
            break;
        }
        checked += 1;
        if candidate.place.is_empty() {
            items.push(candidate.folder);
        }
    }
    Page {
        items,
        next_cursor: (checked < total || total == 1000).then(|| (start + checked).to_string()),
    }
}
