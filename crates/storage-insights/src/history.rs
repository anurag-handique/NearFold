//! How the size of the approved folders changed, from measurements that the app took itself. Nothing is
//! estimated and no gap is filled.
//!
//! The index keeps only the latest state, so the measurements go into a small file of their own, beside
//! the index. It holds the paths of the approved folders, counts and sizes; no names of files.

use crate::category::Category;
use crate::roots;
use crate::{Error, Result};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const VERSION: i64 = 1;

pub struct History {
    connection: Connection,
}

/// One approved folder at the end of one scan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurement {
    pub measured_ns: i64,
    pub files: i64,
    pub bytes: i64,
    pub by_type: BTreeMap<Category, i64>,
}

/// One calendar month (UTC): for each folder its last measurement in that month.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub year: i64,
    pub month: u32,
    pub files: i64,
    pub bytes: i64,
    /// Folders measured in this month, and folders that have been measured by then. When the first is
    /// smaller, the total leaves a folder out and must not be compared with the others.
    pub folders_measured: usize,
    pub folders_known: usize,
}

/// The difference between two measurements of one folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub from_ns: i64,
    pub to_ns: i64,
    pub files: i64,
    pub bytes: i64,
    pub by_type: BTreeMap<Category, i64>,
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;")?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > VERSION {
            return Err(Error::NewerHistory);
        }
        if version == 0 {
            connection.execute_batch(
                "BEGIN;
                 CREATE TABLE measurements (
                     id          INTEGER PRIMARY KEY,
                     folder      TEXT    NOT NULL,
                     measured_ns INTEGER NOT NULL,
                     files       INTEGER NOT NULL,
                     bytes       INTEGER NOT NULL,
                     UNIQUE (folder, measured_ns)
                 );
                 CREATE TABLE measured_types (
                     measurement INTEGER NOT NULL REFERENCES measurements(id) ON DELETE CASCADE,
                     extension   TEXT    NOT NULL,
                     files       INTEGER NOT NULL,
                     bytes       INTEGER NOT NULL,
                     PRIMARY KEY (measurement, extension)
                 ) WITHOUT ROWID;
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Ok(Self { connection })
    }

    /// Call when a scan has finished; calling more often changes nothing. A folder is measured only when
    /// its latest scan was completed and it is at rest. The history of a folder that is no longer approved
    /// is deleted. Returns how many measurements were added.
    pub fn record(&mut self, index: &Connection) -> Result<usize> {
        let moment = index.unchecked_transaction()?;
        let approved = roots::outer(&moment)?;
        let save = self.connection.transaction()?;

        let kept: BTreeSet<&str> = approved.iter().map(|root| root.path.as_str()).collect();
        for folder in folders(&save)? {
            if !kept.contains(folder.as_str()) {
                save.execute("DELETE FROM measurements WHERE folder = ?1", [folder])?;
            }
        }

        let mut added = 0;
        for root in &approved {
            let Some(scanned) = root.last_scan_ns else {
                continue;
            };
            let complete: bool = moment.query_row(
                "SELECT ifnull((SELECT state = 'completed' FROM scan_jobs
                                WHERE root_id = ?1 AND kind = 'scan' AND state <> 'queued'
                                ORDER BY id DESC LIMIT 1), 0)",
                [root.id],
                |row| row.get(0),
            )?;
            if root.status != "ready" || !complete {
                continue;
            }
            let new = save.execute(
                "INSERT OR IGNORE INTO measurements (folder, measured_ns, files, bytes)
                 VALUES (?1, ?2, 0, 0)",
                (&root.path, scanned),
            )?;
            if new == 0 {
                continue;
            }
            let id = save.last_insert_rowid();
            let mut select = moment.prepare_cached(
                "SELECT f.ext, count(*), sum(f.size) FROM files f JOIN directories d ON d.id = f.dir_id
                 WHERE f.missing_ns IS NULL AND d.root_id = ?1 GROUP BY f.ext",
            )?;
            let mut rows = select.query([root.id])?;
            while let Some(row) = rows.next()? {
                save.execute(
                    "INSERT INTO measured_types VALUES (?1, ?2, ?3, ?4)",
                    (
                        id,
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ),
                )?;
            }
            save.execute(
                "UPDATE measurements SET
                     files = (SELECT ifnull(sum(files), 0) FROM measured_types WHERE measurement = ?1),
                     bytes = (SELECT ifnull(sum(bytes), 0) FROM measured_types WHERE measurement = ?1)
                 WHERE id = ?1",
                [id],
            )?;
            added += 1;
        }
        save.commit()?;
        Ok(added)
    }

    /// The approved folders that have measurements.
    pub fn folders(&self) -> Result<Vec<String>> {
        folders(&self.connection)
    }

    /// Every measurement of one folder, oldest first.
    pub fn measurements(&self, folder: &str) -> Result<Vec<Measurement>> {
        let mut result: Vec<Measurement> = Vec::new();
        let mut select = self.connection.prepare_cached(
            "SELECT m.measured_ns, m.files, m.bytes, t.extension, t.bytes
             FROM measurements m LEFT JOIN measured_types t ON t.measurement = m.id
             WHERE m.folder = ?1 ORDER BY m.measured_ns",
        )?;
        let mut rows = select.query([folder])?;
        while let Some(row) = rows.next()? {
            let measured_ns = row.get(0)?;
            if result
                .last()
                .is_none_or(|last| last.measured_ns != measured_ns)
            {
                result.push(Measurement {
                    measured_ns,
                    files: row.get(1)?,
                    bytes: row.get(2)?,
                    by_type: BTreeMap::new(),
                });
            }
            if let (Some(extension), Some(last)) =
                (row.get::<_, Option<String>>(3)?, result.last_mut())
            {
                *last.by_type.entry(Category::of(&extension)).or_default() +=
                    row.get::<_, i64>(4)?;
            }
        }
        Ok(result)
    }

    /// All folders together, month by month. A month without any scan is not listed.
    pub fn by_month(&self) -> Result<Vec<Month>> {
        // (year, month) -> folder -> (files, bytes). Later measurements replace earlier ones.
        let mut months: BTreeMap<(i64, u32), BTreeMap<String, (i64, i64)>> = BTreeMap::new();
        let mut select = self.connection.prepare(
            "SELECT folder, measured_ns, files, bytes FROM measurements ORDER BY measured_ns",
        )?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            months
                .entry(year_month(row.get(1)?))
                .or_default()
                .insert(row.get(0)?, (row.get(2)?, row.get(3)?));
        }
        let mut known = BTreeSet::new();
        Ok(months
            .into_iter()
            .map(|((year, month), folders)| {
                known.extend(folders.keys().cloned());
                Month {
                    year,
                    month,
                    files: folders.values().map(|(files, _)| files).sum(),
                    bytes: folders.values().map(|(_, bytes)| bytes).sum(),
                    folders_measured: folders.len(),
                    folders_known: known.len(),
                }
            })
            .collect())
    }

    /// What changed in one folder between the last measurement at or before `from_ns` (or the first one,
    /// if all are later) and the latest. `None` with fewer than two different measurements.
    pub fn change_since(&self, folder: &str, from_ns: i64) -> Result<Option<Change>> {
        let all = self.measurements(folder)?;
        let start = all
            .iter()
            .rposition(|measurement| measurement.measured_ns <= from_ns)
            .unwrap_or(0);
        let (Some(from), Some(to)) = (all.get(start), all.last()) else {
            return Ok(None);
        };
        if from.measured_ns == to.measured_ns {
            return Ok(None);
        }
        let types: BTreeSet<Category> = from
            .by_type
            .keys()
            .chain(to.by_type.keys())
            .copied()
            .collect();
        let size = |measurement: &Measurement, category| {
            measurement.by_type.get(&category).copied().unwrap_or(0)
        };
        Ok(Some(Change {
            from_ns: from.measured_ns,
            to_ns: to.measured_ns,
            files: to.files - from.files,
            bytes: to.bytes - from.bytes,
            by_type: types
                .into_iter()
                .map(|category| (category, size(to, category) - size(from, category)))
                .collect(),
        }))
    }

    /// Deletes every measurement, for "Delete index" and for the person who wants no history.
    pub fn clear(&mut self) -> Result<()> {
        self.connection.execute("DELETE FROM measurements", [])?;
        Ok(())
    }
}

fn folders(connection: &Connection) -> Result<Vec<String>> {
    Ok(connection
        .prepare_cached("SELECT DISTINCT folder FROM measurements ORDER BY folder")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

/// The UTC year and month of a time, after Howard Hinnant's `civil_from_days`.
fn year_month(ns: i64) -> (i64, u32) {
    let days = ns.div_euclid(crate::DAY_NS) + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let of_year = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    (year + era * 400 + i64::from(month <= 2), month as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_from_times() {
        let at = |seconds: i64| year_month(seconds * 1_000_000_000);
        assert_eq!(at(0), (1970, 1));
        assert_eq!(at(-1), (1969, 12));
        assert_eq!(at(951_782_400), (2000, 2)); // 29 February
        assert_eq!(at(1_798_761_599), (2026, 12));
        assert_eq!(at(1_798_761_600), (2027, 1));
    }
}
