//! "Where did my file go?" Answers from what scans noticed. It cannot bring a deleted file back.

use rusqlite::{Connection, OptionalExtension, Result, params};
use std::collections::HashSet;

/// The table and the triggers that fill it, for a new migration of the index.
pub const TRAIL_SQL: &str = include_str!("trail.sql");

const DAY_NS: i64 = 86_400_000_000_000;
const MATCHES: i64 = 5;

/// A place where a file was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub name: String,
    pub display_folder: String,
    /// When a scan noticed that it was no longer there. It happened some time before.
    pub noticed_ns: i64,
    pub now: Now,
}

/// Numbers are rows of `files`, for the app to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// The index followed it: the same file, by the number the drive gives it, its size and its date.
    Moved(i64),
    /// No longer listed, but these may be it. The best evidence first.
    Maybe(Vec<Match>),
    /// Not found in the approved folders. It may be deleted, skipped or somewhere else: say only that.
    NotListed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub file: i64,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Evidence {
    /// The same number on the same drive, the same size and date: moved to another approved folder.
    SameFile,
    /// Proven by a hash of the whole file. It can be a copy that was there all along.
    SameContents,
    /// The same name, size and date, as after moving to another drive. Not proof.
    SameNameSizeAndDate,
}

struct Facts {
    name: String,
    size: i64,
    modified_ns: Option<i64>,
    file_id: Option<Vec<u8>>,
    full_hash: Option<Vec<u8>>,
    volume: Option<String>,
}

/// Looks for all words of `text` in the names that files had. The newest first, each file once.
pub fn where_is(index: &Connection, text: &str, limit: usize) -> Result<Vec<Answer>> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut answers = Vec::new();
    if words.is_empty() {
        return Ok(answers);
    }
    let mut met = HashSet::new();
    let mut select = index.prepare_cached(
        "SELECT t.id, t.name, t.folder, r.path, t.noticed_ns, t.file, t.lost,
                EXISTS (SELECT 1 FROM files f WHERE f.id = t.file AND f.missing_ns IS NULL)
         FROM trail t JOIN scan_roots r ON r.id = t.root_id ORDER BY t.id DESC",
    )?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        if answers.len() >= limit {
            break;
        }
        let name: String = row.get(1)?;
        let lower = name.to_lowercase();
        if !words.iter().all(|word| lower.contains(word)) {
            continue;
        }
        let (id, file, lost): (i64, Option<i64>, Option<i64>) =
            (row.get(0)?, row.get(5)?, row.get(6)?);
        if !met.insert((file, lost)) {
            continue;
        }
        let now = match file {
            Some(file) if row.get(7)? => Now::Moved(file),
            _ => {
                let matches = facts(index, id, file, lost)?
                    .map_or(Ok(Vec::new()), |facts| look_for(index, &facts))?;
                if matches.is_empty() {
                    Now::NotListed
                } else {
                    Now::Maybe(matches)
                }
            }
        };
        answers.push(Answer {
            name,
            display_folder: display(&row.get::<_, String>(3)?, &row.get::<_, String>(2)?),
            noticed_ns: row.get(4)?,
            now,
        });
    }
    Ok(answers)
}

/// What was last known about the file that this row is about.
fn facts(
    index: &Connection,
    id: i64,
    file: Option<i64>,
    lost: Option<i64>,
) -> Result<Option<Facts>> {
    index
        .prepare_cached(
            "SELECT t.name, t.size, t.modified_ns, t.file_id, t.full_hash, r.volume_id
             FROM trail t JOIN scan_roots r ON r.id = t.root_id
             WHERE t.id = coalesce(?3, (SELECT max(id) FROM trail WHERE file = ?2 AND gone = 1), ?1)",
        )?
        .query_row((id, file, lost), |row| {
            Ok(Facts {
                name: row.get(0)?,
                size: row.get(1)?,
                modified_ns: row.get(2)?,
                file_id: row.get(3)?,
                full_hash: row.get(4)?,
                volume: row.get(5)?,
            })
        })
        .optional()
}

/// Starts from the size, which has an index and has to be the same for each kind of evidence.
fn look_for(index: &Connection, facts: &Facts) -> Result<Vec<Match>> {
    let mut select = index.prepare_cached(
        // On Linux the number holds the drive too, and is 16 bytes long. On Windows the drives must be
        // known to be the same. Some drives keep dates only to two seconds.
        "SELECT id, evidence FROM (
             SELECT f.id AS id, CASE
                 WHEN f.file_id = ?2 AND f.modified_ns IS ?3 AND (length(?2) = 16 OR r.volume_id = ?4) THEN 0
                 WHEN f.size > 0 AND f.full_hash = ?5 THEN 1
                 WHEN f.size > 0 AND f.name = ?6 COLLATE NOCASE
                     AND abs(f.modified_ns - ?3) <= 2000000000 THEN 2
             END AS evidence
             FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
             WHERE f.size = ?1 AND f.missing_ns IS NULL)
         WHERE evidence IS NOT NULL ORDER BY evidence, id LIMIT ?7",
    )?;
    let rows = select.query_map(
        params![
            facts.size,
            facts.file_id,
            facts.modified_ns,
            facts.volume,
            facts.full_hash,
            facts.name,
            MATCHES
        ],
        |row| {
            Ok(Match {
                file: row.get(0)?,
                evidence: match row.get::<_, i64>(1)? {
                    0 => Evidence::SameFile,
                    1 => Evidence::SameContents,
                    _ => Evidence::SameNameSizeAndDate,
                },
            })
        },
    )?;
    rows.collect()
}

fn display(root: &str, folder: &str) -> String {
    if folder.is_empty() {
        return root.to_owned();
    }
    let separator = std::path::MAIN_SEPARATOR_STR;
    format!(
        "{}{separator}{}",
        root.trim_end_matches(['/', '\\']),
        folder.replace('/', separator)
    )
}

/// Forgets what is older than `days` and all but the newest `rows`. Call it after a scan.
pub fn tidy(index: &Connection, now_ns: i64, days: i64, rows: i64) -> Result<()> {
    let transaction = index.unchecked_transaction()?;
    transaction.execute(
        "DELETE FROM trail WHERE noticed_ns < ?1",
        [now_ns.saturating_sub(days.saturating_mul(DAY_NS))],
    )?;
    transaction.execute(
        "DELETE FROM trail WHERE id <= (SELECT id FROM trail ORDER BY id DESC LIMIT 1 OFFSET ?1)",
        [rows.max(0)],
    )?;
    transaction.execute(
        "DELETE FROM trail WHERE lost IS NOT NULL AND lost NOT IN (SELECT id FROM trail)",
        [],
    )?;
    transaction.commit()
}

/// Forgets the places for which `hidden` is true, given the approved folder, the folder in it with '/'
/// between names, and the name. Call it when a skip rule is added, so that its files leave no names behind.
pub fn forget(index: &Connection, mut hidden: impl FnMut(i64, &str, &str) -> bool) -> Result<()> {
    let transaction = index.unchecked_transaction()?;
    let mut chosen: Vec<i64> = Vec::new();
    {
        let mut select = transaction.prepare("SELECT id, root_id, folder, name FROM trail")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            let (folder, name): (String, String) = (row.get(2)?, row.get(3)?);
            if hidden(row.get(1)?, &folder, &name) {
                chosen.push(row.get(0)?);
            }
        }
        let mut delete = transaction.prepare("DELETE FROM trail WHERE id = ?1 OR lost = ?1")?;
        for id in chosen {
            delete.execute([id])?;
        }
    }
    transaction.commit()
}

pub fn clear(index: &Connection) -> Result<()> {
    index.execute("DELETE FROM trail", []).map(|_| ())
}
