//! What uses space. Adds up the file sizes in the index: the size a file has, not the space it takes on
//! the disk, which differs a little for small, compressed and cloud-only files.

use crate::error::Result;
use crate::platform;
use crate::policy;
use crate::types::{
    DayFiles, DriveUse, ExtensionUse, FileAges, FileDates, FolderUse, RootUse, StorageSummary,
};
use rusqlite::Connection;
use std::path::Path;

/// The largest folders are listed; the interface shows the rest as one line.
const FOLDERS: usize = 50;

struct Total {
    root: i64,
    path: String,
    connected: bool,
    files: i64,
    bytes: i64,
}

pub struct Totals {
    roots: Vec<Total>,
    summary: StorageSummary,
}

/// The folders that count, and whether one was left out because it is inside another.
fn outer_roots(moment: &Connection) -> Result<(Vec<Total>, bool)> {
    let mut roots = moment
        .prepare_cached("SELECT id, path, status <> 'unavailable' FROM scan_roots ORDER BY id")?
        .query_map([], |row| {
            Ok(Total {
                root: row.get(0)?,
                path: row.get(1)?,
                connected: row.get(2)?,
                files: 0,
                bytes: 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // Adding a folder inside another is refused. If it happened all the same, the outer one counts.
    let paths: Vec<String> = roots.iter().map(|root| root.path.clone()).collect();
    roots.retain(|root| {
        !paths.iter().any(|other| {
            *other != root.path
                && policy::is_same_or_inside(Path::new(&root.path), Path::new(other))
        })
    });
    let inside = roots.len() < paths.len();
    Ok((roots, inside))
}

fn ids(roots: &[Total]) -> String {
    roots
        .iter()
        .map(|root| root.root.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// The days of the chart, today included.
const DAYS: usize = 30;

/// How many files were last changed on each of the past days, and how old the files are. Days and years
/// begin and end at midnight here, also when the clocks changed in between.
pub fn dates(connection: &Connection) -> Result<FileDates> {
    let moment = connection.unchecked_transaction()?;
    let (roots, inside) = outer_roots(&moment)?;
    let midnight = |change: &str| -> Result<i64> {
        Ok(moment
            .prepare_cached("SELECT unixepoch('now', 'localtime', 'start of day', ?1, 'utc')")?
            .query_row([change], |row| row.get(0))?)
    };
    let starts = (0..DAYS)
        .rev()
        .map(|ago| midnight(&format!("-{ago} days")))
        .collect::<Result<Vec<_>>>()?;
    let (tomorrow, year, two_years, five_years) = (
        midnight("+1 day")?,
        midnight("-1 year")?,
        midnight("-2 years")?,
        midnight("-5 years")?,
    );
    let mut days = [0; DAYS];
    let mut ages = FileAges::default();
    // One pass over the files. Reading the newest by their index first would read many of them twice.
    let mut select = moment.prepare(&if inside {
        format!(
            "SELECT f.modified_ns FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE f.missing_ns IS NULL AND d.root_id IN ({})",
            ids(&roots)
        )
    } else {
        "SELECT modified_ns FROM files WHERE missing_ns IS NULL".to_owned()
    })?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let at: Option<i64> = row.get(0)?;
        let at = at.map(|ns| ns.div_euclid(1_000_000_000));
        *match at {
            Some(at) if at < tomorrow => match starts.partition_point(|start| *start <= at) {
                0 if at >= year => &mut ages.past_year,
                0 if at >= two_years => &mut ages.one_to_two_years,
                0 if at >= five_years => &mut ages.two_to_five_years,
                0 => &mut ages.older,
                day => {
                    days[day - 1] += 1;
                    &mut ages.past_days
                }
            },
            _ => &mut ages.not_known,
        } += 1;
    }
    Ok(FileDates {
        days: starts
            .iter()
            .zip(days)
            .map(|(start, files)| DayFiles {
                start_ms: start * 1000,
                files,
            })
            .collect(),
        ages,
    })
}

/// Reads everything from the index at one moment.
pub fn read(connection: &Connection) -> Result<Totals> {
    let moment = connection.unchecked_transaction()?;
    let (mut roots, _) = outer_roots(&moment)?;
    let counted = ids(&roots);

    let by_extension = moment
        .prepare(&format!(
            "SELECT f.ext, count(*), sum(f.size) FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE f.missing_ns IS NULL AND d.root_id IN ({counted})
             GROUP BY f.ext ORDER BY 3 DESC, 1"
        ))?
        .query_map([], |row| {
            Ok(ExtensionUse {
                extension: row.get(0)?,
                files: row.get(1)?,
                bytes: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let cloud_bytes = moment.query_row(
        &format!(
            "SELECT ifnull(sum(f.size), 0) FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE f.missing_ns IS NULL AND f.os_attributes & {} <> 0 AND d.root_id IN ({counted})",
            platform::CLOUD_ONLY
        ),
        [],
        |row| row.get(0),
    )?;

    // Per folder first, so that the path is cut up once for each folder and not for each file.
    let mut folders: Vec<FolderUse> = Vec::new();
    let mut select = moment.prepare(&format!(
        "WITH sums AS (SELECT dir_id, count(*) AS files, sum(size) AS bytes FROM files
                       WHERE missing_ns IS NULL GROUP BY dir_id)
         SELECT d.root_id,
                iif(instr(d.rel_path, '/') = 0, d.rel_path,
                    substr(d.rel_path, 1, instr(d.rel_path, '/') - 1)) AS top,
                sum(s.files), sum(s.bytes)
         FROM sums s JOIN directories d ON d.id = s.dir_id
         WHERE d.root_id IN ({counted}) GROUP BY 1, 2 ORDER BY 4 DESC, 1, 2"
    ))?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let (id, top): (i64, String) = (row.get(0)?, row.get(1)?);
        let (files, bytes): (i64, i64) = (row.get(2)?, row.get(3)?);
        let Some(root) = roots.iter_mut().find(|root| root.root == id) else {
            continue;
        };
        root.files += files;
        root.bytes += bytes;
        if folders.len() < FOLDERS {
            folders.push(FolderUse {
                display_path: platform::display_folder(&root.path, &top),
                loose: top.is_empty(),
                files,
                bytes,
            });
        }
    }
    Ok(Totals {
        summary: StorageSummary {
            files: roots.iter().map(|root| root.files).sum(),
            bytes: roots.iter().map(|root| root.bytes).sum(),
            cloud_bytes,
            by_extension,
            by_folder: folders,
            by_drive: Vec::new(),
            by_root: roots
                .iter()
                .map(|root| RootUse {
                    root_id: root.root,
                    bytes: root.bytes,
                })
                .collect(),
        },
        roots,
    })
}

impl Totals {
    /// Asks the system about the drives. The index must not be held meanwhile: a drive can be slow.
    pub fn with_drives(mut self) -> StorageSummary {
        let mut drives: Vec<DriveUse> = Vec::new();
        for root in &self.roots {
            let (name, capacity) = platform::drive(Path::new(&root.path));
            if let Some(drive) = drives.iter_mut().find(|drive| drive.name == name) {
                drive.files += root.files;
                drive.bytes += root.bytes;
                drive.connected |= root.connected;
            } else {
                drives.push(DriveUse {
                    name,
                    capacity,
                    connected: root.connected,
                    files: root.files,
                    bytes: root.bytes,
                });
            }
        }
        drives.sort_by_key(|drive| std::cmp::Reverse(drive.bytes));
        self.summary.by_drive = drives;
        self.summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_inside_another_counts_once() {
        let temp = tempfile::tempdir().unwrap();
        let connection = crate::db::open(&temp.path().join("index.db")).unwrap();
        connection
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES
                     (1, '/data/all/inner', 1), (2, '/data/all', 1), (3, '/data/all2', 1);
                 INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1), (2, 2, NULL, '', NULL, 1),
                     (3, 2, 2, 'inner', NULL, 1), (4, 3, NULL, '', NULL, 1);
                 INSERT INTO files (dir_id, name, size, added_scan) VALUES
                     (1, 'a', 10, 1), (3, 'a', 10, 1), (2, 'b', 5, 1), (4, 'c', 1, 1);",
            )
            .unwrap();
        let summary = read(&connection).unwrap().with_drives();
        assert_eq!((summary.files, summary.bytes), (3, 16));
        assert_eq!(
            summary
                .by_drive
                .iter()
                .map(|drive| drive.bytes)
                .sum::<i64>(),
            16
        );
        assert_eq!(
            summary
                .by_folder
                .iter()
                .map(|folder| folder.bytes)
                .sum::<i64>(),
            16
        );
    }

    #[test]
    fn dates_are_counted_by_day_and_age_and_add_up() {
        let temp = tempfile::tempdir().unwrap();
        let connection = crate::db::open(&temp.path().join("index.db")).unwrap();
        connection
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES (1, '/data/all', 1);
                 INSERT INTO directories VALUES (1, 1, NULL, '', NULL, 1);",
            )
            .unwrap();
        // Either side of each midnight that matters, then no date, a date to come, and a missing file.
        for (name, change) in [
            ("today", "'+0 days'"),
            ("yesterday, last second", "'-1 seconds'"),
            ("first day", "'-29 days'"),
            ("before the first day", "'-29 days', '-1 seconds'"),
            ("a year", "'-1 year'"),
            ("over a year", "'-1 year', '-1 seconds'"),
            ("two years", "'-2 years'"),
            ("over two years", "'-2 years', '-1 seconds'"),
            ("over five years", "'-5 years', '-1 seconds'"),
            ("to come", "'+1 day'"),
        ] {
            connection
                .execute(
                    &format!(
                        "INSERT INTO files (dir_id, name, size, added_scan, modified_ns) VALUES (1, ?1, 1, 1,
                         1000000000 * unixepoch('now', 'localtime', 'start of day', {change}, 'utc'))"
                    ),
                    [name],
                )
                .unwrap();
        }
        connection
            .execute_batch(
                "INSERT INTO files (dir_id, name, size, added_scan) VALUES (1, 'no date', 1, 1);
                 INSERT INTO files (dir_id, name, size, added_scan, modified_ns, missing_ns)
                     VALUES (1, 'gone', 1, 1, 1, 1);",
            )
            .unwrap();
        let found = dates(&connection).unwrap();
        let ages = FileAges {
            past_days: 3,
            past_year: 2,
            one_to_two_years: 2,
            two_to_five_years: 1,
            older: 1,
            not_known: 2,
        };
        assert_eq!(found.ages, ages);
        let days: Vec<i64> = found.days.iter().map(|day| day.files).collect();
        assert_eq!(days.len(), DAYS);
        assert_eq!((days[0], days[28], days[29]), (1, 1, 1));
        assert_eq!(days.iter().sum::<i64>(), 3);
        assert!(
            found
                .days
                .is_sorted_by(|one, next| one.start_ms < next.start_ms)
        );

        // A folder inside another is not counted twice.
        connection
            .execute_batch(
                "INSERT INTO scan_roots (id, path, added_ns) VALUES (2, '/data/all/inner', 1);
                 INSERT INTO directories VALUES (2, 2, NULL, '', NULL, 1);
                 INSERT INTO files (dir_id, name, size, added_scan, modified_ns) VALUES (2, 'a', 1, 1, 1);",
            )
            .unwrap();
        assert_eq!(dates(&connection).unwrap().ages, ages);
    }
}
