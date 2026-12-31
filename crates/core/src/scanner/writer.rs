//! The only code that changes entries in the index during a scan.
//!
//! Unchanged files cause no writes at all: a folder's known files are loaded once, matched in memory,
//! and only what is new, different or gone is written.

use super::{Item, Keep, Message, Scan, Wish};
use crate::db;
use crate::error::Result;
use crate::groups;
use crate::log::Event;
use crate::platform::{self, Name};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// A commit happens at least this often, so results appear early and other writers get a turn.
const COMMIT_EVERY: Duration = Duration::from_millis(250);
/// The reasons are kept for this many skipped items; the count stays exact beyond that.
const MAX_REASONS: i64 = 10_000;
/// Skipped items written to the log for each scan.
const MAX_LOGGED: i64 = 100;
/// Old scans kept for the history, for each folder.
const KEPT_JOBS: i64 = 50;

fn forget_text(connection: &Connection, file: i64) -> Result<()> {
    connection
        .prepare_cached("DELETE FROM documents WHERE file_id = ?1")?
        .execute([file])?;
    Ok(())
}

struct Known {
    id: i64,
    size: i64,
    modified_ns: Option<i64>,
    created_ns: Option<i64>,
    attributes: u32,
    file_id: Option<Vec<u8>>,
    missing: bool,
}

struct OpenFolder {
    id: i64,
    /// Files in the index that have not been met yet.
    known: HashMap<Name, Known>,
}

pub struct Writer<'a> {
    scan: &'a Scan,
    connection: Connection,
    transaction: Option<Instant>,
    /// Row IDs of folders begun so far, by token.
    ids: HashMap<u32, i64>,
    open: HashMap<u32, OpenFolder>,
}

impl<'a> Writer<'a> {
    pub fn new(scan: &'a Scan) -> Result<Self> {
        let connection = db::connect(&scan.index)?;
        connection.execute_batch(
            "PRAGMA temp_store = MEMORY;
             CREATE TEMP TABLE gone (id INTEGER PRIMARY KEY);
             CREATE TEMP TABLE kept (id INTEGER PRIMARY KEY);",
        )?;
        Ok(Self {
            scan,
            connection,
            transaction: None,
            ids: HashMap::new(),
            open: HashMap::new(),
        })
    }

    /// Handles messages until every listing thread has finished.
    pub fn receive(&mut self, receiver: &Receiver<Message>) -> Result<()> {
        let mut paused = false;
        self.rest();
        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(message) => {
                    self.begin()?;
                    self.handle(message)?;
                }
                Err(RecvTimeoutError::Timeout) => self.commit()?,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            if self
                .transaction
                .is_some_and(|started| started.elapsed() >= COMMIT_EVERY)
            {
                self.commit()?;
                let give_way = Instant::now();
                while self.scan.waiting.load(Ordering::Acquire) > 0
                    && give_way.elapsed() < Duration::from_secs(1)
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                self.rest();
            }
            let wish = self.scan.control.wish();
            if paused != (wish == Wish::Pause) && matches!(wish, Wish::Run | Wish::Pause) {
                paused = !paused;
                self.record_pause(paused)?;
            }
        }
    }

    /// Keeps to the mode like the listing threads. A pause is noticed below, so this does not wait for it.
    fn rest(&self) {
        let pace = &self.scan.control.pace;
        if let Some(rest) = pace.rest() {
            std::thread::sleep(rest);
            pace.rested();
        }
    }

    fn record_pause(&mut self, paused: bool) -> Result<()> {
        self.begin()?;
        self.connection.execute(
            "UPDATE scan_jobs SET state = ?2, files_seen = ?3 WHERE id = ?1",
            (
                self.scan.job,
                if paused { "paused" } else { "running" },
                self.scan.control.files.load(Ordering::Relaxed),
            ),
        )?;
        self.connection.execute(
            "UPDATE scan_roots SET status = ?2 WHERE id = ?1",
            (self.scan.root, if paused { "paused" } else { "scanning" }),
        )?;
        self.commit()
    }

    fn begin(&mut self) -> Result<()> {
        if self.transaction.is_none() {
            self.connection.execute_batch("BEGIN IMMEDIATE")?;
            self.transaction = Some(Instant::now());
        }
        Ok(())
    }

    pub fn commit(&mut self) -> Result<()> {
        if self.transaction.take().is_some() {
            self.connection.execute_batch("COMMIT")?;
        }
        Ok(())
    }

    fn handle(&mut self, message: Message) -> Result<()> {
        match message {
            Message::Begin {
                token,
                parent,
                path,
            } => self.begin_folder(token, parent, &path),
            Message::Files { token, items } => {
                for item in items {
                    self.file(token, item)?;
                }
                Ok(())
            }
            Message::End { token } => self.end_folder(token),
            Message::Skipped { path, reason, keep } => {
                self.note_skipped(&path, reason)?;
                match keep {
                    Keep::Nothing => {}
                    Keep::File { token, name } => {
                        if let Some(folder) = self.open.get_mut(&token) {
                            folder.known.remove(&name);
                        }
                    }
                    Keep::Folder(path) => {
                        if let Some(id) = self.folder_id(&path)? {
                            self.connection
                                .prepare_cached("INSERT OR IGNORE INTO kept VALUES (?1)")?
                                .execute([id])?;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn folder_id(&self, path: &Name) -> Result<Option<i64>> {
        Ok(self
            .connection
            .prepare_cached(
                "SELECT id FROM directories
                 WHERE root_id = ?1 AND rel_path = ?2 AND ifnull(rel_raw, x'') = ifnull(?3, x'')",
            )?
            .query_row((self.scan.root, &path.text, &path.raw), |row| row.get(0))
            .optional()?)
    }

    fn begin_folder(&mut self, token: u32, parent: Option<u32>, path: &Name) -> Result<()> {
        let parent = parent.and_then(|token| self.ids.get(&token)).copied();
        let mut known = HashMap::new();
        let id = if let Some(id) = self.folder_id(path)? {
            self.connection
                .prepare_cached("UPDATE directories SET seen_scan = ?2 WHERE id = ?1")?
                .execute((id, self.scan.job))?;
            let mut select = self.connection.prepare_cached(
                "SELECT name, name_raw, id, size, modified_ns, created_ns, os_attributes, file_id,
                        missing_ns IS NOT NULL
                 FROM files WHERE dir_id = ?1",
            )?;
            let mut rows = select.query([id])?;
            while let Some(row) = rows.next()? {
                let name = Name {
                    text: row.get(0)?,
                    raw: row.get(1)?,
                };
                let file = Known {
                    id: row.get(2)?,
                    size: row.get(3)?,
                    modified_ns: row.get(4)?,
                    created_ns: row.get(5)?,
                    attributes: row.get(6)?,
                    file_id: row.get(7)?,
                    missing: row.get(8)?,
                };
                known.insert(name, file);
            }
            id
        } else {
            self.connection
                .prepare_cached(
                    "INSERT INTO directories (root_id, parent_id, rel_path, rel_raw, seen_scan)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?
                .execute((self.scan.root, parent, &path.text, &path.raw, self.scan.job))?;
            self.connection.last_insert_rowid()
        };
        self.ids.insert(token, id);
        self.open.insert(token, OpenFolder { id, known });
        Ok(())
    }

    fn file(&mut self, token: u32, item: Item) -> Result<()> {
        let Some(folder) = self.open.get_mut(&token) else {
            return Ok(());
        };
        self.scan.control.files.fetch_add(1, Ordering::Relaxed);
        self.scan
            .control
            .bytes
            .fetch_add(item.size, Ordering::Relaxed);

        let Some(known) = folder.known.remove(&item.name) else {
            self.connection
                .prepare_cached(
                    "INSERT INTO files (dir_id, name, name_raw, ext, size, modified_ns, created_ns,
                                        os_attributes, file_id, added_scan)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )?
                .execute((
                    folder.id,
                    &item.name.text,
                    &item.name.raw,
                    &item.extension,
                    item.size,
                    item.modified_ns,
                    item.created_ns,
                    item.attributes,
                    &item.file_id,
                    self.scan.job,
                ))?;
            return Ok(());
        };

        // A different file under the same name is new content, even with the same size and date.
        let replaced =
            item.file_id.is_some() && known.file_id.is_some() && item.file_id != known.file_id;
        let content_changed =
            replaced || item.size != known.size || item.modified_ns != known.modified_ns;
        let details_changed = item.created_ns != known.created_ns
            || item.attributes != known.attributes
            || item.file_id != known.file_id;
        if content_changed {
            // The text belongs to the old contents.
            forget_text(&self.connection, known.id)?;
        }
        if content_changed || details_changed || known.missing {
            self.connection
                .prepare_cached(
                    "UPDATE files SET size = ?2, modified_ns = ?3, created_ns = ?4,
                         os_attributes = ?5, file_id = ?6, missing_ns = NULL,
                         quick_hash = iif(?7, NULL, quick_hash),
                         full_hash = iif(?7, NULL, full_hash),
                         content_type = iif(?7, NULL, content_type)
                     WHERE id = ?1",
                )?
                .execute((
                    known.id,
                    item.size,
                    item.modified_ns,
                    item.created_ns,
                    item.attributes,
                    &item.file_id,
                    content_changed,
                ))?;
        }
        Ok(())
    }

    fn end_folder(&mut self, token: u32) -> Result<()> {
        if let Some(folder) = self.open.remove(&token) {
            let mut insert = self
                .connection
                .prepare_cached("INSERT OR IGNORE INTO gone VALUES (?1)")?;
            for file in folder.known.values() {
                insert.execute([file.id])?;
            }
        }
        Ok(())
    }

    /// Records why something was left out. Works before the walk starts, too.
    pub fn note_skipped(&mut self, path: &Name, reason: &'static str) -> Result<()> {
        self.begin()?;
        let count = self.scan.control.skipped.fetch_add(1, Ordering::Relaxed);
        if count < MAX_REASONS {
            self.connection
                .prepare_cached(
                    "INSERT INTO scan_errors (job_id, path, reason) VALUES (?1, ?2, ?3)",
                )?
                .execute((self.scan.job, &path.text, reason))?;
        }
        if count < MAX_LOGGED {
            self.scan.log.write(Event::Skipped {
                job: self.scan.job,
                reason,
                path: &path.text,
            });
        }
        Ok(())
    }

    /// Runs only after a complete walk, in one transaction: decides what moved and what is gone.
    pub fn finish(&mut self) -> Result<()> {
        self.commit()?;
        self.begin()?;
        let (root, job) = (self.scan.root, self.scan.job);

        // Whatever lies below a folder that could not be read stays as it was.
        self.connection.execute(
            "WITH RECURSIVE below (id) AS (
                 SELECT id FROM kept
                 UNION SELECT d.id FROM directories d JOIN below b ON d.parent_id = b.id
             )
             UPDATE directories SET seen_scan = ?1
             WHERE seen_scan <> ?1 AND id IN (SELECT id FROM below)",
            [job],
        )?;
        // A folder that began but failed part of the way: its unmet files were not checked either.
        self.connection.execute(
            "DELETE FROM gone WHERE id IN
                 (SELECT f.id FROM files f JOIN kept k ON f.dir_id = k.id)",
            [],
        )?;
        self.connection.execute(
            "INSERT OR IGNORE INTO gone
             SELECT f.id FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE d.root_id = ?1 AND d.seen_scan <> ?2",
            (root, job),
        )?;
        self.apply_moves()?;
        groups::note_places(&self.connection)?;

        // Gone last time and still gone: forget it. Gone for the first time: only mark it.
        self.connection.execute(
            "DELETE FROM files WHERE missing_ns IS NOT NULL AND id IN (SELECT id FROM gone)",
            [],
        )?;
        // What can no longer be found keeps no text, whether it was deleted or is now skipped.
        self.connection.execute(
            "DELETE FROM documents WHERE file_id IN (SELECT id FROM gone)",
            [],
        )?;
        self.connection.execute(
            "UPDATE files SET missing_ns = ?1 WHERE id IN (SELECT id FROM gone)",
            [platform::now_ns()],
        )?;
        // Removes empty branches of folders that no longer exist, from the bottom up.
        while self.connection.execute(
            "DELETE FROM directories WHERE root_id = ?1 AND seen_scan <> ?2
                 AND NOT EXISTS (SELECT 1 FROM files f WHERE f.dir_id = directories.id)
                 AND NOT EXISTS (SELECT 1 FROM directories c WHERE c.parent_id = directories.id)",
            (root, job),
        )? > 0
        {}
        groups::find_again(&self.connection)?;
        self.connection.execute(
            "DELETE FROM scan_jobs WHERE root_id = ?1 AND kind = 'scan' AND id NOT IN (
                 SELECT id FROM scan_jobs WHERE root_id = ?1 AND kind = 'scan' ORDER BY id DESC LIMIT ?2)",
            (root, KEPT_JOBS),
        )?;
        self.commit()
    }

    /// A gone file and a newly added one with the same file ID, size and date are one moved file.
    /// The old row is kept, so that whatever is attached to it later moves with it.
    fn apply_moves(&mut self) -> Result<()> {
        let nothing_gone: bool =
            self.connection
                .query_row("SELECT NOT EXISTS (SELECT 1 FROM gone)", [], |row| {
                    row.get(0)
                })?;
        if nothing_gone {
            return Ok(());
        }
        let last_complete: i64 = self.connection.query_row(
            "SELECT ifnull(max(id), 0) FROM scan_jobs
             WHERE root_id = ?1 AND kind = 'scan' AND state = 'completed'",
            [self.scan.root],
            |row| row.get(0),
        )?;
        self.connection.execute_batch(
            "DROP TABLE IF EXISTS temp.added;
             CREATE TEMP TABLE added (id INTEGER PRIMARY KEY, file_id BLOB, size, modified_ns);",
        )?;
        self.connection.execute(
            "INSERT INTO added
             SELECT f.id, f.file_id, f.size, f.modified_ns
             FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE d.root_id = ?1 AND f.added_scan > ?2 AND f.file_id IS NOT NULL
                 AND f.missing_ns IS NULL AND f.id NOT IN (SELECT id FROM gone)",
            (self.scan.root, last_complete),
        )?;
        self.connection
            .execute_batch("CREATE INDEX temp.added_file ON added (file_id)")?;
        let pairs: Vec<(i64, i64)> = self
            .connection
            .prepare(
                "SELECT g.id, a.id FROM gone g JOIN files f ON f.id = g.id
                 JOIN added a ON a.file_id = f.file_id AND a.size = f.size
                     AND a.modified_ns IS f.modified_ns
                 ORDER BY f.missing_ns IS NOT NULL, g.id, a.id",
            )?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;

        let mut used = HashSet::new();
        for (old, new) in pairs {
            if used.contains(&old) || used.contains(&new) {
                continue;
            }
            used.extend([old, new]);
            type Place = (i64, String, Option<Vec<u8>>, String, u32, Option<i64>);
            let place: Place = self
                .connection
                .prepare_cached(
                    "SELECT dir_id, name, name_raw, ext, os_attributes, created_ns
                     FROM files WHERE id = ?1",
                )?
                .query_row([new], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })?;
            // Another type is read in another way.
            let before: String = self
                .connection
                .prepare_cached("SELECT ext FROM files WHERE id = ?1")?
                .query_row([old], |row| row.get(0))?;
            if before != place.3 {
                forget_text(&self.connection, old)?;
            }
            self.connection
                .prepare_cached("DELETE FROM files WHERE id = ?1")?
                .execute([new])?;
            self.connection
                .prepare_cached(
                    "UPDATE files SET dir_id = ?2, name = ?3, name_raw = ?4, ext = ?5,
                         os_attributes = ?6, created_ns = ?7, missing_ns = NULL
                     WHERE id = ?1",
                )?
                .execute((old, place.0, place.1, place.2, place.3, place.4, place.5))?;
            self.connection
                .prepare_cached("DELETE FROM gone WHERE id = ?1")?
                .execute([old])?;
        }
        Ok(())
    }
}
