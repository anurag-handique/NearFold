//! Sorts the files of one folder into folders below it. This is the only part of Nearfold that changes
//! where a person's files are.
//!
//! A plan changes nothing. Only the moves a person approved are written to the journal, and each move is
//! written there before the disk is touched. A move is always a rename on the same drive: contents are never
//! read, copied or deleted, and the system itself refuses to replace a file. See docs/THREAT-MODEL.md.

use crate::db;
use crate::error::{Error, ErrorCode, Result};
use crate::jobs::Background;
use crate::opening::same;
use crate::platform::{self, Facts, Kind};
use crate::policy;
use crate::scanner::{Control, reason};
use crate::types::{Change, ChangeItem, ChangeState, LooseFolder, Page, Plan, PlanItem, SortBy};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;

pub const FILES: &[&str] = &["changes.db-wal", "changes.db-shm", "changes.db"];
/// A plan has to stay something that a person can read through.
const MAX_ITEMS: i64 = 1000;
const MAX_FOLDERS: i64 = 200;
const SHOWN_CHANGES: i64 = 50;
const PAGE: i64 = 100;

/// Only types with one clear home. Programs, shortcuts, code and unknown types stay where they are,
/// because other files may depend on their place.
const HOMES: &[(&str, &[&str])] = &[
    (
        "Documents",
        &["pdf", "doc", "docx", "odt", "rtf", "txt", "md", "epub"],
    ),
    ("Spreadsheets", &["xls", "xlsx", "ods", "csv", "tsv"]),
    ("Presentations", &["ppt", "pptx", "ppsx", "odp"]),
    (
        "Pictures",
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "svg",
            "raw", "psd",
        ],
    ),
    (
        "Audio",
        &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"],
    ),
    (
        "Videos",
        &[
            "mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg",
        ],
    ),
    ("Archives", &["zip", "rar", "7z", "tar", "gz", "bz2", "xz"]),
];

fn home(extension: &str) -> Option<&'static str> {
    HOMES
        .iter()
        .find(|(_, extensions)| extensions.contains(&extension))
        .map(|(name, _)| *name)
}

/// The names of a folder and of every folder around it, to tell which files are sorted already. A file in
/// a folder named for its type, however deep, must not get another folder of that name inside it.
fn names_around(folder: &Path) -> HashSet<String> {
    let mut names: HashSet<String> = folder
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    // What Windows and most Linux desktops call their folder for audio.
    if names.contains("music") {
        names.insert("audio".to_owned());
    }
    names
}

/// What was planned, kept in memory until the person approves it.
pub struct Draft {
    pub shown: Plan,
    /// The approved folder, and one move for each item that is shown.
    pub root: String,
    pub volume: Option<String>,
    pub moves: Vec<Move>,
}

/// Both paths are inside the approved folder, with '/' between names.
pub struct Move {
    pub from: String,
    pub to: String,
    pub size: i64,
    pub modified_ns: Option<i64>,
    pub file_id: Option<Vec<u8>>,
}

/// Folders that hold files of their own, the fullest first.
pub fn loose_folders(index: &Connection) -> Result<Vec<LooseFolder>> {
    let mut select = index.prepare_cached(
        "SELECT d.id, r.path, d.rel_path, count(*) AS files
         FROM files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
         WHERE f.missing_ns IS NULL AND d.rel_raw IS NULL AND r.status <> 'unavailable'
         GROUP BY d.id HAVING files > 1 ORDER BY files DESC, d.id LIMIT ?1",
    )?;
    let rows = select.query_map([MAX_FOLDERS], |row| {
        Ok(LooseFolder {
            id: row.get(0)?,
            display_path: platform::display_folder(
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
            ),
            files: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A folder that was looked at just now.
pub struct Place {
    pub root_id: i64,
    pub root: String,
    pub volume: Option<String>,
    /// Inside the approved folder, with '/' between names.
    pub relative: String,
    pub at: PathBuf,
}

pub fn folder(index: &Connection, id: i64) -> Result<Place> {
    let (root_id, root, volume, relative): (i64, String, Option<String>, String) = index
        .query_row(
            "SELECT r.id, r.path, r.volume_id, d.rel_path FROM directories d
             JOIN scan_roots r ON r.id = d.root_id WHERE d.id = ?1 AND d.rel_raw IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                "That folder is no longer listed. Scan again.",
            )
        })?;
    let real = real_root(&root, volume.as_deref())?;
    let at = real.join(platform::stored_path(&relative, None));
    let (_held, found) = platform::hold_folder(&at).map_err(|_| gone())?;
    if !same(&found, &at) {
        return Err(gone());
    }
    Ok(Place {
        root_id,
        root,
        volume,
        relative,
        at,
    })
}

/// Programs, shortcuts, code and unknown types stay where they are, with the name they have.
pub fn may_move(extension: &str) -> bool {
    home(extension).is_some()
}

/// Looks at the index and the disk and says what would move where. Changes nothing.
pub fn plan(index: &Connection, id: i64, folder: i64, by: SortBy) -> Result<Draft> {
    if matches!(by, SortBy::Rules | SortBy::Suggested) {
        return Err(Error::invalid("Choose how to sort the files."));
    }
    let Place {
        root,
        volume,
        relative,
        at,
        ..
    } = self::folder(index, folder)?;
    let around = names_around(&at);
    // Names are compared with everything that is there, not only with what the index lists.
    let mut taken: HashMap<String, HashSet<String>> = HashMap::new();
    let (mut items, mut moves) = (Vec::new(), Vec::new());
    let mut select = index.prepare(
        "SELECT name, ext, size, modified_ns, file_id, os_attributes,
                strftime('%Y-%m', modified_ns / 1000000000, 'unixepoch', 'localtime')
         FROM files WHERE dir_id = ?1 AND missing_ns IS NULL AND name_raw IS NULL
         ORDER BY name COLLATE NOCASE",
    )?;
    let mut rows = select.query([folder])?;
    let mut more = false;
    // A folder that holds one kind of file only is sorted already: moving them all one level down
    // separates nothing.
    let (mut kind, mut mixed) = (None::<String>, false);
    while let Some(row) = rows.next()? {
        let (name, extension): (String, String) = (row.get(0)?, row.get(1)?);
        let to = match by {
            SortBy::Type => home(&extension).map(str::to_owned),
            // Only files that have a home, here too: a program must not lose the files beside it.
            SortBy::Month => home(&extension).and(row.get::<_, Option<String>>(6)?),
            SortBy::Rules | SortBy::Suggested => None,
        };
        let Some(to) = to else { continue };
        // The names of Office's lock files.
        if name.starts_with("~$") {
            continue;
        }
        mixed |= *kind.get_or_insert_with(|| to.clone()) != to;
        if around.contains(&to.to_lowercase()) {
            continue;
        }
        if items.len() as i64 == MAX_ITEMS {
            more = true;
            // Looks on until it knows that there is more than one kind.
            if mixed {
                break;
            }
            continue;
        }
        let target = at.join(&to);
        let names = match taken.entry(to.clone()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert(names_in(&target)?),
        };
        let problem = platform::is_cloud_only(row.get(5)?).then_some("cloud_only");
        let mut new_name = name.clone();
        let mut renamed = false;
        if problem.is_none() {
            while !names.insert(platform::compare_key(&new_name)) {
                renamed = true;
                new_name = next_name(&name, &new_name);
            }
        }
        items.push(PlanItem {
            number: items.len() as i64,
            name: name.clone(),
            folder: String::new(),
            new_folder: to.clone(),
            new_name: new_name.clone(),
            renamed,
            problem: problem.map(str::to_owned),
        });
        moves.push(Move {
            from: join(&relative, &name),
            to: join(&join(&relative, &to), &new_name),
            size: row.get(2)?,
            modified_ns: row.get(3)?,
            file_id: row.get(4)?,
        });
    }
    if !mixed {
        (items, moves, more) = (Vec::new(), Vec::new(), false);
    }
    Ok(Draft {
        shown: Plan {
            id,
            folder: platform::display_folder(&root, &relative),
            by,
            items,
            more,
        },
        root,
        volume,
        moves,
    })
}

/// Every name in a folder that may not exist yet.
pub fn names_in(folder: &Path) -> Result<HashSet<String>> {
    match platform::inspect(folder) {
        Ok(found) if found.kind == Kind::Folder && same(&found.path, folder) => {}
        Ok(_) => {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                format!(
                    "A link or a file called {} is where a folder is needed.",
                    folder.file_name().unwrap_or_default().to_string_lossy()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(error) => return Err(error.into()),
    }
    fs::read_dir(folder)?
        .map(|entry| Ok(platform::compare_key(&entry?.file_name().to_string_lossy())))
        .collect()
}

/// "a.txt", "a (2).txt", "a (3).txt".
pub fn next_name(name: &str, last: &str) -> String {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let number = last
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_suffix(extension))
        .and_then(|rest| {
            rest.strip_prefix(" (")?
                .strip_suffix(')')?
                .parse::<u32>()
                .ok()
        })
        .unwrap_or(1);
    format!("{stem} ({}){extension}", number + 1)
}

pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn gone() -> Error {
    Error::new(
        ErrorCode::NotFound,
        "That folder is not where it was. Scan again.",
    )
}

pub fn real_root(root: &str, volume: Option<&str>) -> Result<PathBuf> {
    policy::check_root(Path::new(root), volume).map_err(|_| {
        Error::new(
            ErrorCode::Unavailable,
            "The folder or its drive is not connected.",
        )
    })
}

// The journal

/// The record of moved files for reading, if there is one. Damage in it is not damage in the index.
pub fn journal(data: &Path) -> Result<Option<Connection>> {
    let unreadable = |_| {
        Error::new(
            ErrorCode::Unavailable,
            "The record of moved files could not be read.",
        )
    };
    let Some(journal) = open(data, false).map_err(unreadable)? else {
        return Ok(None);
    };
    let state: String = journal
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|error| unreadable(error.into()))?;
    if state != "ok" {
        return Err(unreadable(Error::damaged()));
    }
    Ok(Some(journal))
}

/// Opens the journal, or makes it when `create` is set.
fn open(data: &Path, create: bool) -> Result<Option<Connection>> {
    let path = data.join("changes.db");
    if !create && !path.exists() {
        return Ok(None);
    }
    let mut journal = db::connect(&path)?;
    journal.pragma_update(None, "journal_mode", "WAL")?;
    // Every step must be on the disk before the next one, even if the power fails.
    journal.pragma_update(None, "synchronous", "FULL")?;
    let version: i32 = journal.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => {
            // Another reader may be making it at this moment, so it looks again when it is its turn to write.
            let transaction = journal.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let version: i32 =
                transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if version == 0 {
                transaction.execute_batch(include_str!("journal.sql"))?;
                transaction.pragma_update(None, "user_version", 1)?;
            }
            transaction.commit()?;
        }
        1 => {}
        _ => {
            return Err(Error::new(
                ErrorCode::IndexTooNew,
                "A newer version of Nearfold wrote the record of changes, so it was left unchanged.",
            ));
        }
    }
    Ok(Some(journal))
}

/// Writes down the approved moves and only those. Returns the approved folder they belong to.
pub fn approve(data: &Path, draft: &Draft, numbers: &[i64]) -> Result<(i64, String)> {
    let chosen: HashSet<i64> = numbers.iter().copied().collect();
    let known = |number: &i64| {
        usize::try_from(*number)
            .ok()
            .and_then(|at| draft.shown.items.get(at))
            .is_some_and(|item| item.problem.is_none())
    };
    if chosen.is_empty() || !chosen.iter().all(known) {
        return Err(Error::invalid("Choose which files to move."));
    }
    let mut journal = open(data, true)?.expect("made when missing");
    let transaction = journal.transaction()?;
    transaction.execute(
        "INSERT INTO changes (kind, root, volume_id, folder, created_ns, task)
         VALUES (?1, ?2, ?3, ?4, ?5, 'move')",
        (
            draft.shown.by.as_str(),
            &draft.root,
            &draft.volume,
            &draft.shown.folder,
            platform::now_ns(),
        ),
    )?;
    let change = transaction.last_insert_rowid();
    {
        let mut insert = transaction.prepare(
            "INSERT INTO items (change_id, from_path, to_path, size, modified_ns, file_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for (number, one) in (0_i64..).zip(&draft.moves) {
            if chosen.contains(&number) {
                insert.execute((
                    change,
                    &one.from,
                    &one.to,
                    one.size,
                    one.modified_ns,
                    &one.file_id,
                ))?;
            }
        }
    }
    transaction.commit()?;
    Ok((change, draft.root.clone()))
}

/// Files of an approved folder that are where Nearfold last put them, and unchanged since: their path for
/// comparing, size and date.
pub fn handled(data: &Path, root: &str) -> Result<HashSet<(String, i64, Option<i64>)>> {
    let Some(journal) = open(data, false)? else {
        return Ok(HashSet::new());
    };
    Ok(journal
        .prepare(
            "SELECT iif(i.state = 'returned', i.from_path, i.to_path), i.size, i.modified_ns
             FROM items i JOIN changes c ON c.id = i.change_id
             WHERE c.root = ?1 AND i.state IN ('moved', 'returned')",
        )?
        .query_map([root], |row| {
            let path: String = row.get(0)?;
            Ok((platform::compare_key(&path), row.get(1)?, row.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Asks for a change to be undone. Returns the approved folder it belongs to.
pub fn ask_undo(data: &Path, change: i64) -> Result<String> {
    let missing = || Error::new(ErrorCode::NotFound, "There is nothing to undo.");
    let journal = open(data, false)?.ok_or_else(missing)?;
    journal
        .query_row(
            "UPDATE changes SET task = 'undo' WHERE id = ?1 AND EXISTS
                 (SELECT 1 FROM items WHERE change_id = ?1 AND state IN ('moved','moving','returning'))
             RETURNING root",
            [change],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(missing)
}

/// Brings the journal in line with the disk after a stop. Call it only while no job works on it.
pub fn settle(data: &Path) -> Result<()> {
    let Some(journal) = open(data, false)? else {
        return Ok(());
    };
    let unfinished: Vec<i64> = journal
        .prepare(
            "SELECT id FROM changes WHERE task IS NOT NULL OR id IN
                 (SELECT change_id FROM items WHERE state IN ('waiting','moving','returning'))",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for change in unfinished {
        journal.execute(
            "UPDATE items SET state = 'kept', reason = 'stopped'
             WHERE change_id = ?1 AND state = 'waiting'",
            [change],
        )?;
        // Without its drive the answer has to wait; undoing asks again.
        if let Ok(work) = Work::load(&journal, change) {
            work.settle()?;
            work.tidy(false)?;
        }
        journal.execute("UPDATE changes SET task = NULL WHERE id = ?1", [change])?;
    }
    Ok(())
}

/// Newest first.
pub fn list(data: &Path, before: i64) -> Result<Page<Change>> {
    let Some(journal) = open(data, false)? else {
        return Ok(Page::of(Vec::new(), SHOWN_CHANGES, |_| 0));
    };
    let mut select = journal.prepare(
        "SELECT c.id, c.kind, c.folder, c.created_ns, c.task,
                sum(i.state IN ('moved','moving','returning')), sum(i.state IN ('kept','waiting')),
                sum(i.state = 'returned')
         FROM changes c JOIN items i ON i.change_id = c.id WHERE c.id < ?1
         GROUP BY c.id ORDER BY c.id DESC LIMIT ?2",
    )?;
    let rows = select.query_map((before, SHOWN_CHANGES + 1), |row| {
        Ok(Change {
            id: row.get(0)?,
            by: SortBy::parse(&row.get::<_, String>(1)?),
            folder: row.get(2)?,
            created_ms: row.get::<_, i64>(3)?.div_euclid(1_000_000),
            state: match row.get::<_, Option<String>>(4)?.as_deref() {
                Some("move") => ChangeState::Moving,
                Some(_) => ChangeState::Undoing,
                None => ChangeState::Ended,
            },
            moved: row.get(5)?,
            kept: row.get(6)?,
            returned: row.get(7)?,
        })
    })?;
    let changes = rows.collect::<rusqlite::Result<_>>()?;
    Ok(Page::of(changes, SHOWN_CHANGES, |change| change.id))
}

pub fn list_items(data: &Path, change: i64, after: i64) -> Result<Page<ChangeItem>> {
    let mut items: Vec<ChangeItem> = Vec::new();
    if let Some(journal) = open(data, false)? {
        items = journal
            .prepare(
                "SELECT id, from_path, to_path, state, reason FROM items
                 WHERE change_id = ?1 AND id > ?2 ORDER BY id LIMIT ?3",
            )?
            .query_map((change, after, PAGE + 1), |row| {
                Ok(ChangeItem {
                    id: row.get(0)?,
                    from: row.get(1)?,
                    to: row.get(2)?,
                    state: row.get(3)?,
                    reason: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    Ok(Page::of(items, PAGE, |item| item.id))
}

// The job

pub struct Organise {
    pub job: Background,
    pub data: PathBuf,
    pub root: i64,
}

/// Does what the journal asks for, and then has the folder scanned, so that search finds the files again.
pub fn run(organise: &Organise) {
    let job = &organise.job;
    job.run(|| {
        // It waits before the first file moves, so that it also follows when Nearfold is stopped by force.
        let index = db::connect(&job.index)?;
        let scan = queue_scan(&index, organise.root)?;
        let done = work(organise).map_err(|error| match error.code {
            // This is about the journal. The index is not damaged.
            ErrorCode::IndexDamaged => Error::new(
                ErrorCode::Internal,
                "The record of moved files could not be read.",
            ),
            _ => error,
        });
        if let Some(scan) = scan
            && job.control.files.load(Ordering::Relaxed) == 0
        {
            index.execute(
                "DELETE FROM scan_jobs WHERE id = ?1 AND state = 'queued'",
                [scan],
            )?;
        }
        done
    });
}

/// Returns the scan if it was added here. One that waits already will do.
fn queue_scan(index: &Connection, root: i64) -> Result<Option<i64>> {
    Ok(index
        .query_row(
            "INSERT INTO scan_jobs (root_id, kind, state, started_ns)
             SELECT ?1, 'scan', 'queued', ?2 WHERE NOT EXISTS (SELECT 1 FROM scan_jobs
                 WHERE root_id = ?1 AND kind = 'scan' AND state = 'queued')
             RETURNING id",
            (root, platform::now_ns()),
            |row| row.get(0),
        )
        .optional()?)
}

/// Returns whether everything asked for was tried.
fn work(organise: &Organise) -> Result<bool> {
    let Some(journal) = open(&organise.data, false)? else {
        return Ok(true);
    };
    let Some((change, task)) = journal
        .query_row(
            "SELECT id, task FROM changes WHERE task IS NOT NULL ORDER BY id LIMIT 1",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()?
    else {
        return Ok(true);
    };
    let work = Work::load(&journal, change)?;
    // A stop during an earlier try may have left files on either side.
    work.settle()?;
    let undo = task == "undo";
    let done = work.each(&organise.job.control, undo)?;
    work.tidy(undo && done)?;
    journal.execute(
        "UPDATE items SET state = 'kept', reason = 'stopped' WHERE change_id = ?1 AND state = 'waiting'",
        [change],
    )?;
    journal.execute("UPDATE changes SET task = NULL WHERE id = ?1", [change])?;
    Ok(done)
}

struct Item {
    id: i64,
    from: String,
    to: String,
    size: i64,
    modified_ns: Option<i64>,
    file_id: Option<Vec<u8>>,
}

impl Item {
    /// The file that was planned, not changed since.
    fn is_unchanged(&self, facts: &Facts) -> bool {
        (self.size, self.modified_ns) == (facts.size, facts.modified_ns)
            && (self.file_id.is_none() || facts.file_id.is_none() || self.file_id == facts.file_id)
    }

    /// The file that was moved. It may have been edited since. Some drives give a file a new identity when
    /// it moves; there its size and date have to do.
    fn is_known(&self, facts: &Facts) -> bool {
        (self.file_id.is_some() && self.file_id == facts.file_id)
            || (self.size, self.modified_ns) == (facts.size, facts.modified_ns)
    }
}

struct Work<'a> {
    journal: &'a Connection,
    change: i64,
    root: PathBuf,
}

impl<'a> Work<'a> {
    fn load(journal: &'a Connection, change: i64) -> Result<Self> {
        let (root, volume): (String, Option<String>) = journal.query_row(
            "SELECT root, volume_id FROM changes WHERE id = ?1",
            [change],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(Self {
            journal,
            change,
            root: real_root(&root, volume.as_deref())?,
        })
    }

    fn items(&self, states: &str, order: &str) -> Result<Vec<Item>> {
        Ok(self
            .journal
            .prepare(&format!(
                "SELECT id, from_path, to_path, size, modified_ns, file_id FROM items
                 WHERE change_id = ?1 AND state IN ({states}) ORDER BY id {order}"
            ))?
            .query_map([self.change], |row| {
                Ok(Item {
                    id: row.get(0)?,
                    from: row.get(1)?,
                    to: row.get(2)?,
                    size: row.get(3)?,
                    modified_ns: row.get(4)?,
                    file_id: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn mark(&self, item: i64, state: &str, reason: Option<&str>) -> Result<()> {
        self.journal.execute(
            "UPDATE items SET state = ?2, reason = ?3 WHERE id = ?1",
            (item, state, reason),
        )?;
        Ok(())
    }

    fn at(&self, relative: &str) -> PathBuf {
        self.root.join(platform::stored_path(relative, None))
    }

    /// Finds out where the files are that were being moved when Nearfold stopped.
    fn settle(&self) -> Result<()> {
        for item in self.items("'moving','returning'", "")? {
            let is_at = |relative: &str| {
                self.take(relative).is_ok_and(|(_folder, file)| {
                    platform::facts(&file).is_ok_and(|facts| item.is_known(&facts))
                })
            };
            if is_at(&item.to) {
                self.mark(item.id, "moved", None)?;
            } else if is_at(&item.from) {
                self.journal.execute(
                    "UPDATE items SET reason = 'stopped',
                         state = CASE state WHEN 'moving' THEN 'kept' ELSE 'returned' END
                     WHERE id = ?1",
                    [item.id],
                )?;
            }
            // Otherwise it stays unclear, and is looked for again when the change is undone.
        }
        Ok(())
    }

    /// Returns false when it was asked to stop.
    fn each(&self, control: &Control, undo: bool) -> Result<bool> {
        let items = if undo {
            self.items("'moved','moving','returning'", "DESC")?
        } else {
            self.items("'waiting'", "")?
        };
        control.total.store(items.len() as i64, Ordering::Relaxed);
        for item in items {
            if !control.may_continue() {
                return Ok(false);
            }
            match self.one(&item, undo)? {
                None => control.files.fetch_add(1, Ordering::Relaxed),
                Some(reason) => {
                    let state = if undo { "moved" } else { "kept" };
                    self.mark(item.id, state, Some(reason))?;
                    control.skipped.fetch_add(1, Ordering::Relaxed)
                }
            };
        }
        Ok(true)
    }

    /// Moves one file, or says why it stays. An error means the journal cannot be written, so nothing more
    /// may be moved.
    fn one(&self, item: &Item, undo: bool) -> Result<Option<&'static str>> {
        let (from, to) = if undo {
            (&item.to, &item.from)
        } else {
            (&item.from, &item.to)
        };
        let (_folder, file) = match self.take(from) {
            Ok(taken) => taken,
            Err(reason) => return Ok(Some(reason)),
        };
        let facts = match platform::facts(&file) {
            Ok(facts) => facts,
            Err(error) => return Ok(Some(reason(&error))),
        };
        if platform::is_cloud_only(facts.attributes) {
            return Ok(Some("cloud_only"));
        }
        let expected = if undo {
            item.is_known(&facts)
        } else {
            item.is_unchanged(&facts)
        };
        if facts.kind != Kind::File || !expected {
            return Ok(Some("changed"));
        }
        let (folder, name) = to.rsplit_once('/').unwrap_or(("", to));
        let _target = match self.folder(folder, !undo)? {
            Ok(held) => held,
            Err(reason) => return Ok(Some(reason)),
        };
        let target = self.at(folder).join(name);
        match platform::inspect(&target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => return Ok(Some("name_taken")),
            Err(error) => return Ok(Some(reason(&error))),
        }
        self.mark(item.id, if undo { "returning" } else { "moving" }, None)?;
        if let Err(error) = platform::move_held(&file, &self.at(from), &target) {
            return Ok(Some(match error.kind() {
                // It appeared in the moment since the check. The system refused to replace it.
                io::ErrorKind::AlreadyExists => "name_taken",
                io::ErrorKind::CrossesDevices => "other_drive",
                io::ErrorKind::StorageFull => "disk_full",
                _ => reason(&error),
            }));
        }
        // Its identity may be new, and it may have been edited since it was planned.
        let now = platform::facts(&file).unwrap_or(facts);
        self.journal.execute(
            "UPDATE items SET state = ?2, reason = NULL, size = ?3, modified_ns = ?4, file_id = ?5
             WHERE id = ?1",
            (
                item.id,
                if undo { "returned" } else { "moved" },
                now.size,
                now.modified_ns,
                now.file_id,
            ),
        )?;
        Ok(None)
    }

    /// Takes hold of a file and its folder, after checking that no part of the way is now a link.
    fn take(&self, relative: &str) -> std::result::Result<(File, File), &'static str> {
        let path = self.at(relative);
        let folder = path.parent().ok_or("not_found")?;
        let (held, real) = platform::hold_folder(folder).map_err(|error| reason(&error))?;
        if !same(&real, folder) {
            return Err("link_skipped");
        }
        let (file, real) = platform::take_to_move(&path).map_err(|error| reason(&error))?;
        if !same(&real, &path) {
            return Err("link_skipped");
        }
        Ok((held, file))
    }

    /// Holds a folder in place, and makes the parts that are missing when `make` is set. Each new folder is
    /// in the journal before it exists.
    fn folder(
        &self,
        relative: &str,
        make: bool,
    ) -> Result<std::result::Result<Vec<File>, &'static str>> {
        let mut held = Vec::new();
        let mut done = String::new();
        for part in std::iter::once("").chain(relative.split('/').filter(|part| !part.is_empty())) {
            done = if part.is_empty() {
                done
            } else {
                join(&done, part)
            };
            let path = self.at(&done);
            let mut found = platform::hold_folder(&path);
            if make
                && matches!(&found, Err(error) if error.kind() == io::ErrorKind::NotFound)
                && platform::inspect(&path).is_err()
            {
                self.journal.execute(
                    "INSERT INTO folders (change_id, path) VALUES (?1, ?2)",
                    (self.change, &done),
                )?;
                if let Err(error) = fs::create_dir(&path) {
                    self.journal.execute(
                        "DELETE FROM folders WHERE id = ?1",
                        [self.journal.last_insert_rowid()],
                    )?;
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Ok(Err(if error.kind() == io::ErrorKind::StorageFull {
                            "disk_full"
                        } else {
                            reason(&error)
                        }));
                    }
                }
                found = platform::hold_folder(&path);
            }
            match found {
                Ok((folder, _)) if !folder.metadata().is_ok_and(|found| found.is_dir()) => {
                    return Ok(Err("no_folder"));
                }
                Ok((folder, real)) if same(&real, &path) => held.push(folder),
                Ok(_) => return Ok(Err("link_skipped")),
                Err(_) => {
                    return Ok(Err(match platform::inspect(&path) {
                        Ok(found) if found.kind == Kind::Link => "link_skipped",
                        Ok(_) => "no_folder",
                        Err(error) => reason(&error),
                    }));
                }
            }
        }
        Ok(Ok(held))
    }

    /// Removes the folders that Nearfold made, the deepest first. The system only removes empty ones. While
    /// moved files are still in their new place this is done only when `always` is set.
    fn tidy(&self, always: bool) -> Result<()> {
        let in_use: bool = self.journal.query_row(
            "SELECT EXISTS (SELECT 1 FROM items
                 WHERE change_id = ?1 AND state IN ('moved','moving','returning'))",
            [self.change],
            |row| row.get(0),
        )?;
        if in_use && !always {
            return Ok(());
        }
        let folders: Vec<(i64, String)> = self
            .journal
            .prepare("SELECT id, path FROM folders WHERE change_id = ?1 ORDER BY id DESC")?
            .query_map([self.change], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, relative) in folders {
            let path = self.at(&relative);
            let ours = platform::inspect(&path)
                .is_ok_and(|found| found.kind == Kind::Folder && same(&found.path, &path));
            if ours && fs::remove_dir(&path).is_ok() {
                self.journal
                    .execute("DELETE FROM folders WHERE id = ?1", [id])?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_can_make_the_journal_at_the_same_time() {
        let data = tempfile::tempdir().unwrap();
        let first = db::connect(&data.path().join("changes.db")).unwrap();
        first.pragma_update(None, "journal_mode", "WAL").unwrap();
        first
            .execute_batch(concat!(
                "BEGIN IMMEDIATE;",
                include_str!("journal.sql"),
                "PRAGMA user_version = 1;"
            ))
            .unwrap();
        std::thread::scope(|scope| {
            let second = scope.spawn(|| open(data.path(), true).map(|journal| journal.is_some()));
            std::thread::sleep(std::time::Duration::from_millis(300));
            first.execute_batch("COMMIT").unwrap();
            assert!(second.join().unwrap().unwrap());
        });
    }

    /// What the whole promise rests on: the system says no, instead of copying and deleting.
    #[test]
    #[ignore = "needs a second drive: node scripts/drives.mjs"]
    fn drive_to_drive_moves_are_refused_by_the_system() {
        let drive =
            std::env::var_os("NEARFOLD_DRIVE").expect("run it with node scripts/drives.mjs");
        let here = tempfile::tempdir().unwrap();
        let there = tempfile::tempdir_in(drive).unwrap();
        for (from, to) in [(here.path(), there.path()), (there.path(), here.path())] {
            let (from, to) = (from.join("a.txt"), to.join("b.txt"));
            fs::write(&from, "contents").unwrap();
            let (file, _) = platform::take_to_move(&from).unwrap();
            let error = platform::move_held(&file, &from, &to).unwrap_err();
            println!("from one drive to another: {error}");
            assert_eq!(error.kind(), io::ErrorKind::CrossesDevices);
            drop(file);
            assert_eq!(fs::read(&from).unwrap(), b"contents");
            assert!(!to.exists());
            fs::remove_file(&from).unwrap();
        }
    }

    #[test]
    fn a_taken_name_gets_the_next_free_number() {
        assert_eq!(next_name("a.txt", "a.txt"), "a (2).txt");
        assert_eq!(next_name("a.txt", "a (2).txt"), "a (3).txt");
        assert_eq!(next_name("a (2).txt", "a (2).txt"), "a (2) (2).txt");
        assert_eq!(next_name(".hidden", ".hidden"), ".hidden (2)");
        assert_eq!(next_name("no type", "no type"), "no type (2)");
    }

    #[test]
    fn every_type_has_one_home() {
        let all: Vec<_> = HOMES.iter().flat_map(|(_, types)| types.iter()).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        for left_alone in ["exe", "lnk", "dll", "js", "", "docm"] {
            assert_eq!(home(left_alone), None);
        }
    }
}
