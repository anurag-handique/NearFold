//! Tags and collections. They exist only in the index: no file is moved or changed for them.

use crate::error::{Error, ErrorCode, Result};
use crate::opening;
use crate::platform;
use crate::saved::clean_name;
use crate::search;
use crate::types::{FileGroup, FileRow, GroupFile, GroupKind, Page};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use std::collections::HashSet;

const PAGE: usize = 100;
const MAX_GROUPS: i64 = 1000;
const MAX_NOTE: usize = 10_000;
/// Lists that are always there: their number, their kind, and the column that puts a file in them.
const BOOKMARKS: i64 = -1;
const NOTES: i64 = -2;
const FIXED: [(i64, GroupKind, &str, &str); 2] = [
    (
        BOOKMARKS,
        GroupKind::Bookmarks,
        "Bookmarks",
        "bookmarked_ns",
    ),
    (NOTES, GroupKind::Notes, "Notes", "noted_ns"),
];
/// How long the groups of a file that is gone are kept, in case it comes back.
const KEEP_LOST_NS: i64 = 90 * 24 * 3600 * 1_000_000_000;

impl GroupKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tag => "tag",
            Self::Collection => "collection",
            Self::Bookmarks => "bookmarks",
            Self::Notes => "notes",
        }
    }
}

fn read_group(row: &Row<'_>) -> rusqlite::Result<FileGroup> {
    let kind: String = row.get(1)?;
    Ok(FileGroup {
        id: row.get(0)?,
        kind: if kind == "tag" {
            GroupKind::Tag
        } else {
            GroupKind::Collection
        },
        name: row.get(2)?,
        files: row.get(3)?,
    })
}

/// Bookmarks and notes come first, once there are any.
pub fn list(connection: &Connection) -> Result<Vec<FileGroup>> {
    let mut all = Vec::new();
    for (id, kind, name, since) in FIXED {
        let files = connection
            .prepare_cached(&format!(
                "SELECT count(*) FROM marked_files m JOIN files f ON f.id = m.file_id
                 WHERE m.{since} IS NOT NULL AND f.missing_ns IS NULL"
            ))?
            .query_row([], |row| row.get(0))?;
        if files > 0 {
            let name = name.to_owned();
            all.push(FileGroup {
                id,
                kind,
                name,
                files,
            });
        }
    }
    let mut select = connection.prepare_cached(
        "SELECT g.id, g.kind, g.name,
                (SELECT count(*) FROM group_files l JOIN marked_files m ON m.id = l.marked_id
                 JOIN files f ON f.id = m.file_id
                 WHERE l.group_id = g.id AND f.missing_ns IS NULL)
         FROM file_groups g ORDER BY g.kind, g.name",
    )?;
    for group in select.query_map([], read_group)? {
        all.push(group?);
    }
    Ok(all)
}

/// The groups that one file is in. Their file counts are left at 0.
pub fn of_file(connection: &Connection, file: i64) -> Result<Vec<FileGroup>> {
    let mut select = connection.prepare_cached(
        "SELECT g.id, g.kind, g.name, 0
         FROM marked_files m JOIN group_files l ON l.marked_id = m.id
         JOIN file_groups g ON g.id = l.group_id
         WHERE m.file_id = ?1 ORDER BY g.kind, g.name",
    )?;
    let groups = select.query_map([file], read_group)?;
    Ok(groups.collect::<rusqlite::Result<_>>()?)
}

pub fn files(connection: &Connection, group: i64, cursor: Option<&str>) -> Result<Page<GroupFile>> {
    let start: usize = cursor
        .map_or(Ok(0), str::parse)
        .map_err(|_| Error::invalid("The next page could not be found."))?;
    let members = match FIXED.iter().find(|(id, ..)| *id == group) {
        Some((.., since)) => format!(
            "SELECT id AS marked_id, {since} AS added_ns FROM marked_files
             WHERE {since} IS NOT NULL AND ?1 < 0"
        ),
        None => "SELECT marked_id, added_ns FROM group_files WHERE group_id = ?1".to_owned(),
    };
    // Both steps see the same moment, even while a scan is writing.
    let moment = connection.unchecked_transaction()?;
    let found: Vec<(i64, i64, Option<String>)> = moment
        .prepare_cached(&format!(
            "SELECT f.id, l.added_ns, m.note
             FROM ({members}) l JOIN marked_files m ON m.id = l.marked_id
             JOIN files f ON f.id = m.file_id
             WHERE f.missing_ns IS NULL
             ORDER BY f.name COLLATE NOCASE, f.id LIMIT ?2 OFFSET ?3"
        ))?
        .query_map((group, PAGE as i64 + 1, start as i64), |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut select = moment.prepare_cached(search::ONE_FILE)?;
    let items = found
        .iter()
        .take(PAGE)
        .map(|(file, added, note)| {
            let file: FileRow = select.query_row([file], search::read_row)?;
            Ok(GroupFile {
                file,
                added_ms: added.div_euclid(1_000_000),
                note: note.clone(),
            })
        })
        .collect::<Result<_>>()?;
    Ok(Page {
        items,
        next_cursor: (found.len() > PAGE).then(|| (start + PAGE).to_string()),
    })
}

/// Whether a file has a bookmark, and its note.
pub fn marks_of(connection: &Connection, file: i64) -> Result<(bool, Option<String>)> {
    let marks = connection
        .prepare_cached(
            "SELECT bookmarked_ns IS NOT NULL, note FROM marked_files WHERE file_id = ?1",
        )?
        .query_row([file], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    Ok(marks.unwrap_or_default())
}

/// The group with that name, made if there is none.
fn find_or_add(connection: &Connection, kind: GroupKind, name: &str) -> Result<i64> {
    let name = clean_name(name)?;
    let known: Option<i64> = connection
        .query_row(
            "SELECT id FROM file_groups WHERE kind = ?1 AND name = ?2",
            (kind.as_str(), &name),
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = known {
        return Ok(id);
    }
    let count: i64 =
        connection.query_row("SELECT count(*) FROM file_groups", [], |row| row.get(0))?;
    if count >= MAX_GROUPS {
        return Err(Error::invalid(
            "There are 1,000 tags and collections. Delete one first.",
        ));
    }
    connection.execute(
        "INSERT INTO file_groups (kind, name) VALUES (?1, ?2)",
        (kind.as_str(), &name),
    )?;
    Ok(connection.last_insert_rowid())
}

fn taken(kind: GroupKind) -> Error {
    Error::invalid(if kind == GroupKind::Tag {
        "There is a tag with this name already."
    } else {
        "There is a collection with this name already."
    })
}

fn gone() -> Error {
    Error::new(ErrorCode::NotFound, "That tag or collection was deleted.")
}

pub fn add(connection: &Connection, kind: GroupKind, name: &str) -> Result<i64> {
    if !matches!(kind, GroupKind::Tag | GroupKind::Collection) {
        return Err(Error::invalid("Only tags and collections can be made."));
    }
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let count = |connection: &Connection| -> Result<i64> {
        Ok(connection.query_row("SELECT count(*) FROM file_groups", [], |row| row.get(0))?)
    };
    let before = count(&transaction)?;
    let id = find_or_add(&transaction, kind, name)?;
    if count(&transaction)? == before {
        return Err(taken(kind));
    }
    transaction.commit()?;
    Ok(id)
}

pub fn rename(connection: &Connection, id: i64, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let kind: String = transaction
        .query_row("SELECT kind FROM file_groups WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?
        .ok_or_else(gone)?;
    let other: bool = transaction.query_row(
        "SELECT EXISTS (SELECT 1 FROM file_groups WHERE kind = ?1 AND name = ?2 AND id <> ?3)",
        (&kind, &name, id),
        |row| row.get(0),
    )?;
    if other {
        return Err(taken(if kind == "tag" {
            GroupKind::Tag
        } else {
            GroupKind::Collection
        }));
    }
    transaction.execute("UPDATE file_groups SET name = ?2 WHERE id = ?1", (id, name))?;
    Ok(transaction.commit()?)
}

/// Deletes the group, never a file.
pub fn delete(connection: &Connection, id: i64) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    transaction.execute("DELETE FROM file_groups WHERE id = ?1", [id])?;
    forget_unused(&transaction)?;
    Ok(transaction.commit()?)
}

pub(crate) fn forget_unused(connection: &Connection) -> Result<()> {
    connection.execute(
        "DELETE FROM marked_files WHERE bookmarked_ns IS NULL AND note IS NULL AND NOT EXISTS
             (SELECT 1 FROM group_files l WHERE l.marked_id = marked_files.id)
             AND NOT EXISTS (SELECT 1 FROM version_decisions d
                 WHERE d.one_id = marked_files.id OR d.other_id = marked_files.id)
             AND NOT EXISTS (SELECT 1 FROM date_corrections c WHERE c.marked_id = marked_files.id)
             AND NOT EXISTS (SELECT 1 FROM reminders r WHERE r.marked_id = marked_files.id)",
        [],
    )?;
    Ok(())
}

/// Puts a file in exactly these groups, and in tags with these names, which are made if needed. An empty
/// note removes the note.
pub fn set(
    connection: &Connection,
    file: i64,
    groups: &[i64],
    new_tags: &[String],
    note: &str,
) -> Result<()> {
    let note = note.trim().replace("\r\n", "\n").replace('\0', "");
    if note.chars().count() > MAX_NOTE {
        return Err(Error::invalid(
            "The note is too long. It can have 10,000 characters.",
        ));
    }
    if groups.len() + new_tags.len() > MAX_GROUPS as usize {
        return Err(Error::invalid("That is too many tags."));
    }
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let marked = mark(&transaction, file)?;
    let mut wanted: HashSet<i64> = groups.iter().copied().collect();
    for name in new_tags {
        wanted.insert(find_or_add(&transaction, GroupKind::Tag, name)?);
    }
    let before: HashSet<i64> = transaction
        .prepare("SELECT group_id FROM group_files WHERE marked_id = ?1")?
        .query_map([marked], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for group in before.difference(&wanted) {
        transaction.execute(
            "DELETE FROM group_files WHERE group_id = ?1 AND marked_id = ?2",
            (group, marked),
        )?;
    }
    for group in wanted.difference(&before) {
        let added = transaction.execute(
            "INSERT INTO group_files (group_id, marked_id, added_ns)
             SELECT id, ?2, ?3 FROM file_groups WHERE id = ?1",
            (group, marked, platform::now_ns()),
        )?;
        if added == 0 {
            return Err(gone());
        }
    }
    let note = Some(note).filter(|note| !note.is_empty());
    transaction.execute(
        "UPDATE marked_files SET note = ?2, noted_ns = iif(?2 IS NULL, NULL, ?3)
         WHERE id = ?1 AND note IS NOT ?2",
        (marked, note, platform::now_ns()),
    )?;
    forget_unused(&transaction)?;
    Ok(transaction.commit()?)
}

pub fn set_bookmark(connection: &Connection, file: i64, on: bool) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    if on {
        let marked = mark(&transaction, file)?;
        transaction.execute(
            "UPDATE marked_files SET bookmarked_ns = ?2 WHERE id = ?1 AND bookmarked_ns IS NULL",
            (marked, platform::now_ns()),
        )?;
    } else {
        transaction.execute(
            "UPDATE marked_files SET bookmarked_ns = NULL WHERE file_id = ?1",
            [file],
        )?;
        forget_unused(&transaction)?;
    }
    Ok(transaction.commit()?)
}

/// Out of the notes nothing is taken: that would delete what the person wrote.
pub fn take_out(connection: &Connection, group: i64, file: i64) -> Result<()> {
    if group == BOOKMARKS {
        return set_bookmark(connection, file, false);
    }
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    transaction.execute(
        "DELETE FROM group_files WHERE group_id = ?1
             AND marked_id = (SELECT id FROM marked_files WHERE file_id = ?2)",
        (group, file),
    )?;
    forget_unused(&transaction)?;
    Ok(transaction.commit()?)
}

pub(crate) fn mark(connection: &Connection, file: i64) -> Result<i64> {
    let known: Option<i64> = connection
        .query_row(
            "SELECT id FROM marked_files WHERE file_id = ?1",
            [file],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = known {
        return Ok(id);
    }
    let added = connection.execute(
        "INSERT INTO marked_files
             (file_id, root_path, rel_path, name, os_id, size, modified_ns, created_ns)
         SELECT f.id, r.path, d.rel_path, f.name, f.file_id, f.size, f.modified_ns, f.created_ns
         FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
         WHERE f.id = ?1 AND f.missing_ns IS NULL",
        [file],
    )?;
    if added == 0 {
        return Err(opening::gone());
    }
    Ok(connection.last_insert_rowid())
}

/// The files of a folder that leaves Nearfold leave their groups as well. Call it before the folder is
/// deleted.
pub fn forget_root(connection: &Connection, root: i64) -> Result<()> {
    connection.execute(
        "DELETE FROM marked_files WHERE root_path = (SELECT path FROM scan_roots WHERE id = ?1)",
        [root],
    )?;
    Ok(())
}

fn none_marked(connection: &Connection) -> Result<bool> {
    let none = connection.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM marked_files)",
        [],
        |row| row.get(0),
    )?;
    Ok(none)
}

/// After a complete scan, before the entries of files that are gone are deleted: notes where each marked
/// file is now.
pub fn note_places(connection: &Connection) -> Result<()> {
    if none_marked(connection)? {
        return Ok(());
    }
    connection.execute(
        "UPDATE marked_files AS m SET (root_path, rel_path, name, os_id, size, modified_ns, created_ns) =
             (SELECT r.path, d.rel_path, f.name, f.file_id, f.size, f.modified_ns, f.created_ns
              FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
              WHERE f.id = m.file_id),
             lost_ns = NULL
         WHERE EXISTS (SELECT 1 FROM files f WHERE f.id = m.file_id AND f.missing_ns IS NULL)",
        [],
    )?;
    Ok(())
}

/// After a complete scan: finds marked files whose entry is lost under another entry. First by the number
/// the disk gave the file, which stays when it is renamed or moved on the same drive, then by its place.
pub fn find_again(connection: &Connection) -> Result<()> {
    if none_marked(connection)? {
        return Ok(());
    }
    const LOST: &str = "(m.file_id IS NULL
        OR EXISTS (SELECT 1 FROM files old WHERE old.id = m.file_id AND old.missing_ns IS NOT NULL))";
    // The number alone is not proof: once a file is deleted, some drives give its number to another.
    let by_number = format!(
        "SELECT m.id, f.id FROM marked_files m JOIN files f ON f.file_id = m.os_id
         WHERE {LOST} AND f.missing_ns IS NULL
             AND ((f.size = m.size AND f.modified_ns = m.modified_ns) OR f.created_ns = m.created_ns)
         ORDER BY m.id, f.id"
    );
    let by_place = format!(
        "SELECT m.id, f.id FROM marked_files m JOIN scan_roots r ON r.path = m.root_path
         JOIN directories d ON d.root_id = r.id AND d.rel_path = m.rel_path
         JOIN files f ON f.dir_id = d.id AND f.name = m.name
         WHERE {LOST} AND f.missing_ns IS NULL AND f.name_raw IS NULL
         ORDER BY m.id, f.id"
    );
    for sql in [by_number, by_place] {
        let pairs: Vec<(i64, i64)> = connection
            .prepare(&sql)?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut done = HashSet::new();
        for (marked, file) in pairs {
            if done.insert(marked) {
                attach(connection, marked, file)?;
            }
        }
    }
    let now = platform::now_ns();
    connection.execute(
        &format!("UPDATE marked_files AS m SET lost_ns = ?1 WHERE lost_ns IS NULL AND {LOST}"),
        [now],
    )?;
    connection.execute(
        "DELETE FROM marked_files WHERE lost_ns < ?1",
        [now - KEEP_LOST_NS],
    )?;
    note_places(connection)
}

fn attach(connection: &Connection, marked: i64, file: i64) -> Result<()> {
    let other: Option<i64> = connection
        .query_row(
            "SELECT id FROM marked_files WHERE file_id = ?1",
            [file],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(other) = other {
        // It was put in groups at its new place as well, so it is in all of them.
        connection.execute(
            "INSERT OR IGNORE INTO group_files (group_id, marked_id, added_ns)
             SELECT group_id, ?2, added_ns FROM group_files WHERE marked_id = ?1",
            (marked, other),
        )?;
        // Both notes are kept, because a person wrote both.
        connection.execute(
            "UPDATE marked_files AS m SET
                 bookmarked_ns = ifnull(m.bookmarked_ns, old.bookmarked_ns),
                 note = CASE WHEN m.note IS NULL OR m.note = old.note THEN old.note
                             WHEN old.note IS NULL THEN m.note
                             ELSE old.note || char(10) || m.note END,
                 noted_ns = ifnull(m.noted_ns, old.noted_ns)
             FROM (SELECT * FROM marked_files WHERE id = ?1) AS old WHERE m.id = ?2",
            (marked, other),
        )?;
        // What would not fit is deleted with the old entry.
        for column in ["one_id", "other_id"] {
            connection.execute(
                &format!(
                    "UPDATE OR IGNORE version_decisions SET {column} = ?2 WHERE {column} = ?1"
                ),
                (marked, other),
            )?;
        }
        for table in ["date_corrections", "reminders"] {
            connection.execute(
                &format!("UPDATE OR IGNORE {table} SET marked_id = ?2 WHERE marked_id = ?1"),
                (marked, other),
            )?;
        }
        connection.execute("DELETE FROM marked_files WHERE id = ?1", [marked])?;
    } else {
        connection.execute(
            "UPDATE marked_files SET file_id = ?2 WHERE id = ?1",
            (marked, file),
        )?;
    }
    Ok(())
}
