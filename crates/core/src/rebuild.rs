//! Replaces a damaged index with a new one that keeps the folders, skip rules, settings, saved searches, tags
//! and collections that can still be read. The list of files is not kept: scanning makes it again from the files themselves.

use crate::db;
use crate::error::Result;
use crate::file_rules;
use crate::policy::{self, ExclusionKind};
use crate::settings;
use crate::types::RebuildResult;
use rusqlite::{Connection, OpenFlags, Row};
use std::fs;
use std::io;
use std::path::Path;

/// Where the new index is prepared. One left behind by a stop part of the way is thrown away.
const NEW: &str = "index-new.db";
pub const FILES: &[&str] = &["index.db-wal", "index.db-shm", "index.db"];
const NEW_FILES: &[&str] = &["index-new.db-wal", "index-new.db-shm", NEW];

/// The last value says whether it was watched.
type Folder = (i64, String, Option<String>, i64, bool);
type Rule = (Option<i64>, String, String);
/// Name, choices, whether it was limited to a folder, and that folder.
type Search = (String, String, bool, Option<i64>);
/// A file with tags or collections: its ID, place, number on the disk, size and dates.
type Marked = (
    i64,
    String,
    String,
    String,
    Option<Vec<u8>>,
    i64,
    Option<i64>,
    Option<i64>,
);

/// Marked file, since when it has a bookmark, its note and when that was changed.
type Note = (i64, Option<i64>, Option<String>, Option<i64>);

/// Marked file, the date it is about, the day, and for a reminder how long before.
type Dated = (i64, i64, Option<String>, Option<i64>);

#[derive(Default)]
struct Saved {
    /// `None` when that part could not be read to its end.
    folders: (Vec<Folder>, bool),
    rules: (Vec<Rule>, bool),
    settings: (Vec<(String, String)>, bool),
    searches: (Vec<Search>, bool),
    /// ID, kind and name.
    groups: (Vec<(i64, String, String)>, bool),
    marked: (Vec<Marked>, bool),
    /// Group, marked file and when it was added.
    links: (Vec<(i64, i64, i64)>, bool),
    notes: (Vec<Note>, bool),
    private: (Vec<String>, bool),
    /// Two marked files and whether they belong together.
    versions: (Vec<(i64, i64, bool)>, bool),
    /// Corrected dates, without a number of days, and reminders with one.
    dates: (Vec<Dated>, bool),
}

/// The old index stays in place until the new one is complete.
pub fn rebuild(data: &Path) -> Result<RebuildResult> {
    remove(data, NEW_FILES)?;
    let saved = read(&data.join("index.db")).unwrap_or_default();
    let result = write(&data.join(NEW), &saved)?;
    // The old log must go first: beside the new index it would not belong to it.
    remove(data, &FILES[..2])?;
    fs::rename(data.join(NEW), data.join("index.db"))?;
    Ok(result)
}

pub fn remove(data: &Path, names: &[&str]) -> io::Result<()> {
    names
        .iter()
        .try_for_each(|name| match fs::remove_file(data.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        })
}

fn read(path: &Path) -> Result<Saved> {
    // Cannot create or change anything, whatever state the file is in.
    let old = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let ours: i32 = old.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if ours != db::APPLICATION_ID {
        return Ok(Saved::default());
    }
    let version: i32 = old.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(Saved {
        folders: rows(
            &old,
            if version < 14 {
                "SELECT id, path, volume_id, added_ns, 0 FROM scan_roots"
            } else {
                "SELECT id, path, volume_id, added_ns, watched FROM scan_roots"
            },
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        ),
        rules: rows(
            &old,
            "SELECT root_id, kind, pattern FROM exclusions",
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ),
        settings: rows(&old, "SELECT key, value FROM app_settings", |row| {
            Ok((row.get(0)?, row.get(1)?))
        }),
        searches: since(5, version, || {
            rows(
                &old,
                "SELECT name, search, in_folder, root_id FROM saved_searches",
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
        }),
        groups: since(6, version, || {
            rows(&old, "SELECT id, kind, name FROM file_groups", |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
        }),
        marked: since(6, version, || {
            rows(
                &old,
                "SELECT id, root_path, rel_path, name, os_id, size, modified_ns, created_ns
                 FROM marked_files",
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
        }),
        links: since(6, version, || {
            rows(
                &old,
                "SELECT group_id, marked_id, added_ns FROM group_files",
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        }),
        notes: since(8, version, || {
            rows(
                &old,
                "SELECT id, bookmarked_ns, note, noted_ns FROM marked_files",
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
        }),
        versions: since(12, version, || {
            rows(
                &old,
                "SELECT one_id, other_id, together FROM version_decisions",
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        }),
        dates: since(13, version, || {
            rows(
                &old,
                "SELECT marked_id, key, day, NULL FROM date_corrections
                 UNION ALL SELECT marked_id, key, day, days_before FROM reminders",
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
        }),
        private: since(10, version, || {
            rows(&old, "SELECT path FROM private_folders", |row| row.get(0))
        }),
    })
}

/// Older versions did not have these, so nothing is lost.
fn since<T>(first: i32, version: i32, read: impl Fn() -> (Vec<T>, bool)) -> (Vec<T>, bool) {
    if version < first {
        (Vec::new(), true)
    } else {
        read()
    }
}

/// Every row up to the first that cannot be read, and whether that was all of them.
fn rows<T>(
    old: &Connection,
    sql: &str,
    read: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
) -> (Vec<T>, bool) {
    let mut kept = Vec::new();
    let all: rusqlite::Result<()> = (|| {
        let mut select = old.prepare(sql)?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            kept.push(read(row)?);
        }
        Ok(())
    })();
    (kept, all.is_ok())
}

/// Everything kept is checked again, because damage can also change what is stored.
fn write(path: &Path, saved: &Saved) -> Result<RebuildResult> {
    let new = db::open(path)?;
    let transaction = new.unchecked_transaction()?;
    let (mut folders, mut rules_kept) = (0, saved.rules.1);
    for (id, path, volume, added, watched) in &saved.folders.0 {
        if *id > 0 && Path::new(path).is_absolute() && !path.contains('\0') {
            folders += transaction.execute(
                "INSERT OR IGNORE INTO scan_roots (id, path, volume_id, added_ns, watched)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                (id, path, volume, added, watched),
            )?;
        }
    }
    for (root, kind, pattern) in &saved.rules.0 {
        let kind = match kind.as_str() {
            "path" => ExclusionKind::Path,
            "dir_name" => ExclusionKind::DirName,
            "extension" => ExclusionKind::Extension,
            _ => {
                rules_kept = false;
                continue;
            }
        };
        let Ok(pattern) = policy::clean_pattern(kind, pattern) else {
            rules_kept = false;
            continue;
        };
        transaction.execute(
            "INSERT INTO exclusions (root_id, kind, pattern)
             SELECT ?1, ?2, ?3 WHERE ?1 IS NULL OR EXISTS (SELECT 1 FROM scan_roots WHERE id = ?1)",
            (root, kind.as_str(), &pattern),
        )?;
    }
    if !rules_kept {
        // Skipping too much is safer than reading what the person had left out.
        policy::add_missing_defaults(&transaction)?;
    }
    for (key, value) in &saved.settings.0 {
        settings::restore(&transaction, key, value)?;
        file_rules::restore(&transaction, key, value)?;
    }
    for path in &saved.private.0 {
        transaction.execute(
            "INSERT OR IGNORE INTO private_folders (path) VALUES (?1)",
            [path],
        )?;
    }
    if !saved.private.1 {
        // Some may be missing, so nothing more is noted until the person switches it on again.
        settings::set(&transaction, settings::REMEMBER_OPENED, "off")?;
    }
    for (name, search, in_folder, root) in &saved.searches.0 {
        // The folder's number is the same as before, if the folder was kept.
        transaction.execute(
            "INSERT OR IGNORE INTO saved_searches (name, search, in_folder, root_id)
             VALUES (?1, ?2, ?3, (SELECT id FROM scan_roots WHERE id = ?4))",
            (name, search, in_folder, root),
        )?;
    }
    for (id, kind, name) in &saved.groups.0 {
        transaction.execute(
            "INSERT OR IGNORE INTO file_groups (id, kind, name)
             SELECT ?1, ?2, ?3 WHERE ?2 IN ('tag', 'collection')",
            (id, kind, name),
        )?;
    }
    // Their files are found again by the scan that follows.
    for marked in &saved.marked.0 {
        transaction.execute(
            "INSERT OR IGNORE INTO marked_files
                 (id, root_path, rel_path, name, os_id, size, modified_ns, created_ns)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            marked.clone(),
        )?;
    }
    for note in &saved.notes.0 {
        transaction.execute(
            "UPDATE marked_files SET bookmarked_ns = ?2, note = ?3, noted_ns = ?4 WHERE id = ?1",
            note.clone(),
        )?;
    }
    for link in &saved.links.0 {
        transaction.execute(
            "INSERT OR IGNORE INTO group_files (group_id, marked_id, added_ns)
             SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM file_groups WHERE id = ?1)
                 AND EXISTS (SELECT 1 FROM marked_files WHERE id = ?2)",
            *link,
        )?;
    }
    for (marked, key, day, days_before) in &saved.dates.0 {
        let sql = match days_before {
            None => {
                "INSERT OR IGNORE INTO date_corrections (marked_id, key, day)
                 SELECT ?1, ?2, ?3 WHERE ?4 IS NULL AND EXISTS (SELECT 1 FROM marked_files WHERE id = ?1)"
            }
            Some(_) => {
                "INSERT OR IGNORE INTO reminders (marked_id, key, day, days_before)
                 SELECT ?1, ?2, ?3, ?4 WHERE ?3 IS NOT NULL AND EXISTS (SELECT 1 FROM marked_files WHERE id = ?1)"
            }
        };
        transaction.execute(sql, (marked, key, day, days_before))?;
    }
    for decision in &saved.versions.0 {
        transaction.execute(
            "INSERT OR IGNORE INTO version_decisions (one_id, other_id, together)
             SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM marked_files WHERE id = ?1)
                 AND EXISTS (SELECT 1 FROM marked_files WHERE id = ?2)",
            *decision,
        )?;
    }
    transaction.execute(
        "INSERT OR IGNORE INTO app_settings VALUES ('index.ready', 'yes')",
        [],
    )?;
    transaction.commit()?;
    // Everything into the one file, which is about to be renamed.
    new.pragma_update(None, "journal_mode", "DELETE")?;
    new.close().map_err(|(_, error)| error)?;
    Ok(RebuildResult {
        folders: folders as i64,
        folders_kept: saved.folders.1,
        rules_kept,
        settings_kept: saved.settings.1 && saved.private.1,
        library_kept: saved.searches.1
            && saved.groups.1
            && saved.marked.1
            && saved.links.1
            && saved.notes.1
            && saved.versions.1
            && saved.dates.1,
    })
}
