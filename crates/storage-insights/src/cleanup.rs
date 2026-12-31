//! Things that may be worth a look. Each one is a count and a list to preview. Nothing here opens,
//! changes, moves or deletes a file, there is no function that could, and nothing is ever called safe to
//! delete. Acting on a suggestion is the person's choice, through the organiser with its own preview and
//! approval.
//!
//! "Not changed" goes by the dates in the index. It does not say that a file was not used.

use crate::roots::{self, Root};
use crate::{DAY_NS, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A download untouched for this long is listed for review.
const DOWNLOAD_DAYS: i64 = 90;
/// A folder untouched for this long is a candidate for an archive.
const ARCHIVE_DAYS: i64 = 730;
/// Smaller folders are not worth a suggestion.
const ARCHIVE_BYTES: i64 = 100 * 1024 * 1024;
pub const PAGE: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "folder", rename_all = "camelCase")]
pub enum Kind {
    /// Old files in a folder named Downloads.
    Downloads,
    /// Files with the same contents, as proven by the last check for copies.
    ExtraCopies,
    /// Folders in which nothing changed for two years.
    Archive,
    /// An approved folder (by number) with files that have no copy in another approved folder.
    Backup(i64),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    #[serde(flatten)]
    pub kind: Kind,
    pub title: String,
    pub reason: String,
    /// Files concerned; for copies, the files beyond the first of each group.
    pub files: i64,
    pub bytes: i64,
}

/// One line of a preview.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// A row of `directories` for an archive candidate, otherwise a row of `files`. For copies it is one
    /// file of the group.
    pub id: i64,
    pub name: String,
    pub folder: String,
    pub files: i64,
    pub bytes: i64,
    pub modified_ns: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub entries: Vec<Entry>,
    /// Where the next page starts, if there is one.
    pub next: Option<usize>,
}

/// Largest first within each kind. A kind with nothing to show is left out.
pub fn suggestions(connection: &Connection, now_ns: i64) -> Result<Vec<Suggestion>> {
    let moment = connection.unchecked_transaction()?;
    let approved = roots::outer(&moment)?;
    let mut found = Vec::new();
    let mut add = |kind, title: String, reason: String, entries: &[Entry]| {
        if !entries.is_empty() {
            found.push(Suggestion {
                kind,
                title,
                reason,
                files: entries.iter().map(|entry| entry.files).sum(),
                bytes: entries.iter().map(|entry| entry.bytes).sum(),
            });
        }
    };

    add(
        Kind::Downloads,
        "Review your Downloads folder".into(),
        format!("Files that have not changed for {DOWNLOAD_DAYS} days."),
        &downloads(&moment, &approved, now_ns)?,
    );
    let copies = extra_copies(&moment, &approved)?;
    add(
        Kind::ExtraCopies,
        "Extra copies".into(),
        format!(
            "Groups of files with the same contents: {}. Counted at the last check for copies.",
            copies.len()
        ),
        &copies,
    );
    add(
        Kind::Archive,
        "Archive candidates".into(),
        "Folders in which nothing has changed for two years.".into(),
        &archive(&moment, &approved, now_ns)?,
    );
    // With one approved folder, "no copy elsewhere" would only repeat that there is one folder.
    if approved.len() > 1 {
        for root in &approved {
            add(
                Kind::Backup(root.id),
                format!("Backup of {}", roots::last_name(&root.path)),
                "Files with no copy in another approved folder. Nearfold cannot see backups anywhere else."
                    .into(),
                &without_copy(&moment, &approved, root.id)?,
            );
        }
    }
    Ok(found)
}

/// What one suggestion is about, a page at a time. An empty page when there is nothing (any more).
pub fn preview(connection: &Connection, kind: Kind, start: usize, now_ns: i64) -> Result<Preview> {
    let moment = connection.unchecked_transaction()?;
    let approved = roots::outer(&moment)?;
    let all = match kind {
        Kind::Downloads => downloads(&moment, &approved, now_ns)?,
        Kind::ExtraCopies => extra_copies(&moment, &approved)?,
        Kind::Archive => archive(&moment, &approved, now_ns)?,
        Kind::Backup(root) => without_copy(&moment, &approved, root)?,
    };
    let end = start.saturating_add(PAGE);
    Ok(Preview {
        next: (end < all.len()).then_some(end),
        entries: all.into_iter().skip(start).take(PAGE).collect(),
    })
}

fn largest_first(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
    entries
}

struct Folder {
    id: i64,
    root: usize,
    parent: Option<i64>,
    relative: String,
    files: i64,
    bytes: i64,
    newest: Option<i64>,
    /// A file without a date could be new.
    undated: bool,
}

/// Every folder with what lies directly in it.
fn tree(connection: &Connection, approved: &[Root]) -> Result<Vec<Folder>> {
    let places: HashMap<i64, usize> = approved
        .iter()
        .enumerate()
        .map(|(place, root)| (root.id, place))
        .collect();
    let mut select = connection.prepare(&format!(
        "SELECT d.id, d.root_id, d.parent_id, d.rel_path, count(f.id), ifnull(sum(f.size), 0),
                max(f.modified_ns), count(f.id) > count(f.modified_ns)
         FROM directories d LEFT JOIN files f ON f.dir_id = d.id AND f.missing_ns IS NULL
         WHERE d.root_id IN ({}) GROUP BY d.id",
        roots::id_list(approved)
    ))?;
    let folders = select
        .query_map([], |row| {
            Ok(Folder {
                id: row.get(0)?,
                root: places[&row.get::<_, i64>(1)?],
                parent: row.get(2)?,
                relative: row.get(3)?,
                files: row.get(4)?,
                bytes: row.get(5)?,
                newest: row.get(6)?,
                undated: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(folders)
}

fn downloads(connection: &Connection, approved: &[Root], now_ns: i64) -> Result<Vec<Entry>> {
    let cutoff = now_ns.saturating_sub(DOWNLOAD_DAYS * DAY_NS);
    let is_downloads = |name: &str| name.eq_ignore_ascii_case("downloads");
    let mut entries = Vec::new();
    // The later of the two dates: a download can keep the date that it had on the server.
    let mut files = connection.prepare_cached(
        "SELECT id, name, size, modified_ns FROM files
         WHERE dir_id = ?1 AND missing_ns IS NULL AND modified_ns < ?2
             AND ifnull(created_ns, modified_ns) < ?2",
    )?;
    for folder in tree(connection, approved)? {
        let root = &approved[folder.root];
        let inside = is_downloads(roots::last_name(&root.path))
            || folder.relative.split('/').any(is_downloads);
        if !inside {
            continue;
        }
        let shown = roots::display(&root.path, &folder.relative);
        let found = files.query_map((folder.id, cutoff), |row| {
            Ok(Entry {
                id: row.get(0)?,
                name: row.get(1)?,
                folder: shown.clone(),
                files: 1,
                bytes: row.get(2)?,
                modified_ns: row.get(3)?,
            })
        })?;
        for entry in found {
            entries.push(entry?);
        }
    }
    Ok(largest_first(entries))
}

/// The folders, as high up as possible, in which nothing changed for long. Approved folders themselves are
/// not suggested.
fn archive(connection: &Connection, approved: &[Root], now_ns: i64) -> Result<Vec<Entry>> {
    let cutoff = now_ns.saturating_sub(ARCHIVE_DAYS * DAY_NS);
    let mut folders = tree(connection, approved)?;
    // Longest paths first, so that each folder is complete before it is added to its parent.
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.relative.len()));
    let places: HashMap<i64, usize> = folders
        .iter()
        .enumerate()
        .map(|(place, folder)| (folder.id, place))
        .collect();
    for place in 0..folders.len() {
        let child = &folders[place];
        let (files, bytes, newest, undated) =
            (child.files, child.bytes, child.newest, child.undated);
        if let Some(&parent) = child.parent.and_then(|id| places.get(&id)) {
            let parent = &mut folders[parent];
            parent.files += files;
            parent.bytes += bytes;
            parent.newest = parent.newest.max(newest);
            parent.undated |= undated;
        }
    }
    let quiet = |folder: &Folder| {
        folder.parent.is_some()
            && !folder.undated
            && folder.newest.is_some_and(|newest| newest < cutoff)
    };
    let entries = folders
        .iter()
        .filter(|folder| quiet(folder) && folder.bytes >= ARCHIVE_BYTES)
        .filter(|folder| {
            !folder
                .parent
                .and_then(|id| places.get(&id))
                .is_some_and(|&parent| quiet(&folders[parent]))
        })
        .map(|folder| {
            let root = &approved[folder.root];
            let parent = folder
                .relative
                .rsplit_once('/')
                .map_or("", |(head, _)| head);
            Entry {
                id: folder.id,
                name: roots::last_name(&folder.relative).to_owned(),
                folder: roots::display(&root.path, parent),
                files: folder.files,
                bytes: folder.bytes,
                modified_ns: folder.newest,
            }
        })
        .collect();
    Ok(largest_first(entries))
}

/// One entry for each group of equal files, with the space beyond the first. Two names of one file (hard
/// links) are one file. The same rules as the list of duplicates in the app.
fn extra_copies(connection: &Connection, approved: &[Root]) -> Result<Vec<Entry>> {
    let mut select = connection.prepare(&format!(
        "SELECT min(f.id), f.size,
                count(DISTINCT iif(f.file_id IS NULL, 'row ' || f.id,
                    ifnull(r.volume_id, r.id) || ' ' || hex(f.file_id))) AS copies
         FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
         WHERE f.full_hash IS NOT NULL AND f.missing_ns IS NULL AND r.status <> 'unavailable'
             AND d.root_id IN ({})
         GROUP BY f.full_hash HAVING copies > 1",
        roots::id_list(approved)
    ))?;
    let groups = select
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut entries = Vec::with_capacity(groups.len());
    for (id, size, copies) in groups {
        let mut entry = file_entry(connection, approved, id)?;
        entry.files = copies - 1;
        entry.bytes = (copies - 1) * size;
        entries.push(entry);
    }
    Ok(largest_first(entries))
}

/// Files of one approved folder that are proven to have no copy in another one. A file that could have a
/// copy, but was not compared yet, is left out: nothing is claimed about it. Empty files and files that are
/// only in the cloud are left out as well.
fn without_copy(connection: &Connection, approved: &[Root], root: i64) -> Result<Vec<Entry>> {
    let Some(place) = approved.iter().position(|approved| approved.id == root) else {
        return Ok(Vec::new());
    };
    // The bits that mark a file as stored in the cloud on Windows; nothing sets them on Linux.
    let cloud = if cfg!(windows) { 0x0044_1000 } else { 0 };
    let others = roots::id_list(approved);
    let mut select = connection.prepare(&format!(
        "SELECT f.id, f.name, d.rel_path, f.size, f.modified_ns
         FROM files f JOIN directories d ON d.id = f.dir_id
         WHERE d.root_id = ?1 AND f.missing_ns IS NULL AND f.size > 0
             AND f.os_attributes & {cloud} = 0
             AND NOT EXISTS (
                 SELECT 1 FROM files g JOIN directories e ON e.id = g.dir_id
                 WHERE g.size = f.size AND g.missing_ns IS NULL
                     AND e.root_id <> ?1 AND e.root_id IN ({others})
                     -- Not proven different.
                     AND ifnull(g.quick_hash = f.quick_hash OR length(g.quick_hash) = 0
                                OR length(f.quick_hash) = 0, 1)
                     AND ifnull(g.full_hash = f.full_hash, 1))"
    ))?;
    let entries = select
        .query_map([root], |row| {
            Ok(Entry {
                id: row.get(0)?,
                name: row.get(1)?,
                folder: roots::display(&approved[place].path, &row.get::<_, String>(2)?),
                files: 1,
                bytes: row.get(3)?,
                modified_ns: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(largest_first(entries))
}

fn file_entry(connection: &Connection, approved: &[Root], id: i64) -> Result<Entry> {
    let mut select = connection.prepare_cached(
        "SELECT f.name, d.root_id, d.rel_path, f.modified_ns
         FROM files f JOIN directories d ON d.id = f.dir_id WHERE f.id = ?1",
    )?;
    Ok(select.query_row([id], |row| {
        let root: i64 = row.get(1)?;
        let path = approved
            .iter()
            .find(|approved| approved.id == root)
            .map_or("", |root| root.path.as_str());
        Ok(Entry {
            id,
            name: row.get(0)?,
            folder: roots::display(path, &row.get::<_, String>(2)?),
            files: 1,
            bytes: 0,
            modified_ns: row.get(3)?,
        })
    })?)
}
