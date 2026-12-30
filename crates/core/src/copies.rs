//! Finds exact copies: the same size, then the same first and last 64 KiB, then the same BLAKE3 hash of
//! the whole file. Reads only, never writes to a file, and never starts a download.
//!
//! Every hash is stored as soon as it is known, so a job that was stopped goes on where it was. Before a
//! stored hash is used again, the file on the disk must still have the size, date and identity it had.
//!
//! Empty files are left out: they are all the same and use no space. Several names of one file (hard
//! links) count as one, because removing one of them would free nothing.

use crate::content;
use crate::db;
use crate::error::{Error, Result};
use crate::log::{Event, Log};
use crate::opening::same;
use crate::platform::{self, Facts, Kind};
use crate::policy;
use crate::scanner::{Control, Wish, lock, reason};
use crate::types::{CopyRow, DuplicateGroup, DuplicateSummary, Page};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Read from each end of a file before reading all of it.
const EDGE: usize = 64 * 1024;
/// Memory used for reading, whatever the size of the file.
const BUFFER: usize = 1024 * 1024;
/// Opening many small files is mostly waiting, so several are open at once.
const THREADS: usize = 4;
/// Files larger than this are read one at a time, so that a slow drive need not jump between them.
const LARGE: i64 = 4 * 1024 * 1024;
const SAVE_EVERY: Duration = Duration::from_millis(250);
const MAX_WAITING: usize = 1000;
const MAX_REASONS: i64 = 10_000;
const MAX_LOGGED: i64 = 100;
const KEPT_JOBS: i64 = 20;
const PAGE: i64 = 100;

/// One file, whatever its names. Files on drives that give no identity count as different.
const IDENTITY: &str = "ifnull(ifnull(r.volume_id, r.id) || ':' || hex(f.file_id), f.id)";
const PLACED: &str =
    "files f JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id";

/// Files worth comparing: another one has the same size. The same rule says whether a new check is due.
fn worth_comparing() -> String {
    format!(
        "f.missing_ns IS NULL AND f.size > 0 AND f.os_attributes & {} = 0
         AND r.status <> 'unavailable'
         AND EXISTS (SELECT 1 FROM files g
                     WHERE g.size = f.size AND g.missing_ns IS NULL AND g.id <> f.id)",
        platform::CLOUD_ONLY
    )
}

pub struct Compare {
    pub index: PathBuf,
    pub job: i64,
    pub control: Arc<Control>,
    pub waiting: Arc<AtomicUsize>,
    pub damaged: Arc<AtomicBool>,
    pub log: Arc<Log>,
}

enum Outcome {
    Completed,
    Stopped,
}

/// Why one file could not be compared, or that the job should stop.
enum Problem {
    Skip(&'static str),
    Stop,
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Skip(match error.kind() {
            // Shorter than the system said a moment ago.
            io::ErrorKind::UnexpectedEof => "changed",
            _ => reason(&error),
        })
    }
}

struct Root {
    path: PathBuf,
    volume: Option<String>,
    checked: Option<(Instant, std::result::Result<PathBuf, &'static str>)>,
}

struct Row {
    id: i64,
    root: i64,
    folder: PathBuf,
    name: PathBuf,
    size: i64,
    modified_ns: Option<i64>,
    file_id: Option<Vec<u8>>,
    quick: Option<Vec<u8>>,
    full: Option<Vec<u8>>,
}

/// One real file, with every row that names it.
struct Distinct {
    rows: Vec<usize>,
    quick: Vec<u8>,
    full: Option<Vec<u8>>,
}

struct Found {
    id: i64,
    size: i64,
    modified_ns: Option<i64>,
    /// Empty when the file could not be compared, so that it does not look like one never tried.
    quick: Vec<u8>,
    full: Option<Vec<u8>>,
    content_type: Option<&'static str>,
}

/// Runs the job to its end and records the result. Errors end the job, never the app.
pub fn run(compare: &Compare) {
    let started = Instant::now();
    compare.log.write(Event::CopiesStarted { job: compare.job });
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| all(compare)))
        .unwrap_or_else(|_| {
            Err(Error::new(
                crate::ErrorCode::Internal,
                "Finding copies stopped because of a fault in Nearfold.",
            ))
        });
    let state = match (&result, compare.control.wish()) {
        (Ok(Outcome::Completed), _) => "completed",
        (Ok(Outcome::Stopped), Wish::Interrupt) => "interrupted",
        (Ok(Outcome::Stopped), _) => "cancelled",
        (Err(_), _) => "failed",
    };
    for error in [result.err(), record_end(compare, state).err()]
        .into_iter()
        .flatten()
    {
        if error.code == crate::ErrorCode::IndexDamaged {
            compare.damaged.store(true, Ordering::Release);
        }
        compare.log.write(Event::Failed { code: error.code });
    }
    compare.log.write(Event::CopiesEnded {
        job: compare.job,
        state,
        files: compare.control.files.load(Ordering::Relaxed),
        skipped: compare.control.skipped.load(Ordering::Relaxed),
        ms: started.elapsed().as_millis(),
    });
    compare.control.finished.store(true, Ordering::Release);
}

fn record_end(compare: &Compare, state: &str) -> Result<()> {
    let connection = db::connect(&compare.index)?;
    let control = &compare.control;
    connection.execute(
        "UPDATE scan_jobs SET state = ?2, files_seen = ?3, bytes_seen = ?4, errors = ?5,
             finished_ns = ?6 WHERE id = ?1",
        (
            compare.job,
            state,
            control.files.load(Ordering::Relaxed),
            control.bytes.load(Ordering::Relaxed),
            control.skipped.load(Ordering::Relaxed),
            platform::now_ns(),
        ),
    )?;
    connection.execute(
        "DELETE FROM scan_jobs WHERE kind = 'copies' AND id NOT IN (
             SELECT id FROM scan_jobs WHERE kind = 'copies' ORDER BY id DESC LIMIT ?1)",
        [KEPT_JOBS],
    )?;
    Ok(())
}

/// Files of one size are only compared with each other, so each size can be handled on its own thread.
fn all(compare: &Compare) -> Result<Outcome> {
    let mut first = Work::new(compare)?;
    first.look_at_roots()?;
    // Only sizes and IDs stay in memory. The largest come first, because they matter most.
    let candidates: Vec<(i64, i64)> = first
        .connection
        .prepare(&format!(
            "SELECT f.size, f.id FROM {PLACED} WHERE {} ORDER BY f.size DESC, f.id",
            worth_comparing()
        ))?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    drop(first);
    let control = &compare.control;
    control
        .total
        .store(candidates.len() as i64, Ordering::Relaxed);
    let groups = Mutex::new(candidates.chunk_by(|one, other| one.0 == other.0));
    let large = Mutex::new(());
    let work = || -> Result<bool> {
        let mut work = Work::new(compare)?;
        let mut go_on = true;
        while go_on {
            let Some(group) = lock(&groups).next() else {
                break;
            };
            let _alone = (group[0].0 > LARGE).then(|| lock(&large));
            go_on = work.one_size(group)?;
        }
        work.save()?;
        Ok(go_on)
    };
    let results: Vec<Result<bool>> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    let result = work();
                    if result.is_err() {
                        // The others need not go on.
                        control.ask(Wish::Interrupt);
                    }
                    result
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|fault| std::panic::resume_unwind(fault))
            })
            .collect()
    });
    let mut completed = true;
    for result in results {
        completed &= result?;
    }
    Ok(if completed {
        Outcome::Completed
    } else {
        Outcome::Stopped
    })
}

struct Work<'a> {
    compare: &'a Compare,
    connection: Connection,
    roots: HashMap<i64, Root>,
    found: Vec<Found>,
    saved: Instant,
    buffer: Vec<u8>,
}

impl<'a> Work<'a> {
    fn new(compare: &'a Compare) -> Result<Self> {
        let connection = db::connect(&compare.index)?;
        let roots = connection
            .prepare("SELECT id, path, volume_id FROM scan_roots")?
            .query_map([], |row| {
                let root = Root {
                    path: row.get::<_, String>(1)?.into(),
                    volume: row.get(2)?,
                    checked: None,
                };
                Ok((row.get(0)?, root))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            compare,
            connection,
            roots,
            found: Vec::new(),
            saved: Instant::now(),
            buffer: vec![0; BUFFER],
        })
    }

    /// A drive that is not there is noted once, and its files are left out.
    fn look_at_roots(&mut self) -> Result<()> {
        let ids: Vec<i64> = self.roots.keys().copied().collect();
        for id in ids {
            let found = self.root(id);
            self.connection.execute(
                "UPDATE scan_roots SET status = ?2 WHERE id = ?1",
                (
                    id,
                    if found.is_ok() {
                        "ready"
                    } else {
                        "unavailable"
                    },
                ),
            )?;
            if let Err(reason) = found {
                let shown = platform::display_path(&self.roots[&id].path);
                self.note(&shown, reason)?;
            }
        }
        Ok(())
    }

    /// The folder's true path, confirmed at most a second ago.
    fn root(&mut self, id: i64) -> std::result::Result<PathBuf, &'static str> {
        let root = self.roots.get_mut(&id).ok_or("root_unavailable")?;
        if let Some((when, result)) = &root.checked
            && when.elapsed() < Duration::from_secs(1)
        {
            return result.clone();
        }
        let result = policy::check_root(&root.path, root.volume.as_deref());
        root.checked = Some((Instant::now(), result.clone()));
        result
    }

    fn load(&self, id: i64) -> Result<Option<Row>> {
        let mut select = self.connection.prepare_cached(
            "SELECT f.id, d.root_id, d.rel_path, d.rel_raw, f.name, f.name_raw, f.size,
                    f.modified_ns, f.file_id, nullif(f.quick_hash, x''), f.full_hash
             FROM files f JOIN directories d ON d.id = f.dir_id
             WHERE f.id = ?1 AND f.missing_ns IS NULL",
        )?;
        let row = select.query_row([id], |row| {
            let stored = |text: usize, raw: usize| -> rusqlite::Result<PathBuf> {
                let raw: Option<Vec<u8>> = row.get(raw)?;
                let text: String = row.get(text)?;
                Ok(platform::stored_path(&text, raw.as_deref()))
            };
            Ok(Row {
                id: row.get(0)?,
                root: row.get(1)?,
                folder: stored(2, 3)?,
                name: stored(4, 5)?,
                size: row.get(6)?,
                modified_ns: row.get(7)?,
                file_id: row.get(8)?,
                quick: row.get(9)?,
                full: row.get(10)?,
            })
        });
        Ok(row.optional()?)
    }

    /// Compares files of one size. Returns false when the job should stop.
    fn one_size(&mut self, group: &[(i64, i64)]) -> Result<bool> {
        let mut rows = Vec::with_capacity(group.len());
        for (_, id) in group {
            rows.extend(self.load(*id)?);
        }
        let mut distinct: Vec<Distinct> = Vec::new();
        let mut known: HashMap<(Option<String>, Vec<u8>), usize> = HashMap::new();
        for (at, row) in rows.iter().enumerate() {
            if !self.compare.control.may_continue() {
                return Ok(false);
            }
            match self.begin(row) {
                Ok((mut file, facts)) => {
                    let identity = facts.file_id.clone().map(|id| {
                        let volume = self
                            .roots
                            .get(&row.root)
                            .and_then(|root| root.volume.clone());
                        (volume, id)
                    });
                    if let Some(first) = identity.as_ref().and_then(|identity| known.get(identity))
                    {
                        if row.file_id.is_none() {
                            // The list of files cannot tell that this is one file, so say it here.
                            self.skip(row, "same_file")?;
                        } else {
                            distinct[*first].rows.push(at);
                        }
                    } else {
                        match self.quick(row, &mut file, &facts) {
                            Ok((quick, full)) => {
                                known.extend(identity.map(|identity| (identity, distinct.len())));
                                distinct.push(Distinct {
                                    rows: vec![at],
                                    quick,
                                    full,
                                });
                            }
                            Err(Problem::Skip(reason)) => self.skip(row, reason)?,
                            Err(Problem::Stop) => return Ok(false),
                        }
                    }
                }
                Err(Problem::Skip(reason)) => self.skip(row, reason)?,
                Err(Problem::Stop) => return Ok(false),
            }
            self.compare.control.files.fetch_add(1, Ordering::Relaxed);
            self.save_if_due()?;
        }

        let mut alike: BTreeMap<Vec<u8>, Vec<usize>> = BTreeMap::new();
        for (at, one) in distinct.iter().enumerate() {
            alike.entry(one.quick.clone()).or_default().push(at);
        }
        for at in alike.into_values().filter(|same| same.len() > 1).flatten() {
            if distinct[at].full.is_some() {
                continue;
            }
            let row = &rows[distinct[at].rows[0]];
            self.save()?;
            match self.full(row) {
                Ok(hash) => distinct[at].full = Some(hash),
                Err(Problem::Skip(reason)) => {
                    self.skip(row, reason)?;
                    distinct[at].quick.clear();
                }
                Err(Problem::Stop) => return Ok(false),
            }
            self.keep(&rows, &distinct[at]);
        }
        for one in &distinct {
            self.keep(&rows, one);
        }
        self.save_if_due()?;
        Ok(true)
    }

    fn keep(&mut self, rows: &[Row], one: &Distinct) {
        for row in one.rows.iter().map(|at| &rows[*at]) {
            if row.quick.as_ref() != Some(&one.quick) || row.full != one.full {
                self.found.push(Found {
                    id: row.id,
                    size: row.size,
                    modified_ns: row.modified_ns,
                    quick: one.quick.clone(),
                    full: one.full.clone(),
                    content_type: None,
                });
            }
        }
    }

    /// Opens a file after the same checks as opening it for the person, plus: it is still the file that
    /// the last scan saw, and its contents are on this PC.
    fn begin(&mut self, row: &Row) -> std::result::Result<(File, Facts), Problem> {
        let folder = self
            .root(row.root)
            .map_err(Problem::Skip)?
            .join(&row.folder);
        open_checked(
            &folder.join(&row.name),
            row.size,
            row.modified_ns,
            row.file_id.as_deref(),
        )
    }

    fn quick(
        &mut self,
        row: &Row,
        file: &mut File,
        facts: &Facts,
    ) -> std::result::Result<(Vec<u8>, Option<Vec<u8>>), Problem> {
        if let Some(quick) = &row.quick {
            return Ok((quick.clone(), row.full.clone()));
        }
        let size = usize::try_from(row.size).unwrap_or(usize::MAX);
        let small = size <= 2 * EDGE;
        let part = if small { size } else { 2 * EDGE };
        if small {
            file.read_exact(&mut self.buffer[..part])?;
        } else {
            file.read_exact(&mut self.buffer[..EDGE])?;
            file.seek(SeekFrom::End(-(EDGE as i64)))?;
            file.read_exact(&mut self.buffer[EDGE..part])?;
        }
        if platform::facts(file)? != *facts {
            return Err(Problem::Skip("changed"));
        }
        self.compare
            .control
            .bytes
            .fetch_add(part as i64, Ordering::Relaxed);
        let hash = blake3::hash(&self.buffer[..part]).as_bytes().to_vec();
        // A small file has now been read in full.
        let full = small.then(|| hash.clone());
        self.found.push(Found {
            id: row.id,
            size: row.size,
            modified_ns: row.modified_ns,
            quick: hash.clone(),
            full: full.clone(),
            content_type: Some(content::detect(&self.buffer[..part.min(content::HEAD)])),
        });
        Ok((hash, full))
    }

    fn full(&mut self, row: &Row) -> std::result::Result<Vec<u8>, Problem> {
        let (mut file, facts) = self.begin(row)?;
        let mut hasher = blake3::Hasher::new();
        let mut total = 0;
        loop {
            if !self.compare.control.may_continue() {
                return Err(Problem::Stop);
            }
            let read = match file.read(&mut self.buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.into()),
            };
            hasher.update(&self.buffer[..read]);
            total += read as i64;
            self.compare
                .control
                .bytes
                .fetch_add(read as i64, Ordering::Relaxed);
            if total > row.size {
                break;
            }
        }
        if total != row.size || platform::facts(&file)? != facts {
            return Err(Problem::Skip("changed"));
        }
        Ok(hasher.finalize().as_bytes().to_vec())
    }

    fn skip(&mut self, row: &Row, reason: &'static str) -> Result<()> {
        let root = self
            .roots
            .get(&row.root)
            .map(|root| root.path.join(&row.folder));
        let shown = platform::display_path(&root.unwrap_or_default().join(&row.name));
        self.note(&shown, reason)?;
        self.found.push(Found {
            id: row.id,
            size: row.size,
            modified_ns: row.modified_ns,
            quick: Vec::new(),
            full: None,
            content_type: None,
        });
        Ok(())
    }

    fn note(&self, path: &str, reason: &'static str) -> Result<()> {
        let count = self.compare.control.skipped.fetch_add(1, Ordering::Relaxed);
        if count < MAX_REASONS {
            self.connection
                .prepare_cached(
                    "INSERT INTO scan_errors (job_id, path, reason) VALUES (?1, ?2, ?3)",
                )?
                .execute((self.compare.job, path, reason))?;
        }
        if count < MAX_LOGGED {
            let job = self.compare.job;
            self.compare.log.write(Event::Skipped { job, reason, path });
        }
        Ok(())
    }

    fn save_if_due(&mut self) -> Result<()> {
        if self.found.len() >= MAX_WAITING || self.saved.elapsed() >= SAVE_EVERY {
            self.save()?;
            let give_way = Instant::now();
            while self.compare.waiting.load(Ordering::Acquire) > 0
                && give_way.elapsed() < Duration::from_secs(1)
            {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(())
    }

    /// Nothing is read while the index is being written, so other changes never wait for a large file.
    fn save(&mut self) -> Result<()> {
        self.saved = Instant::now();
        if self.found.is_empty() {
            return Ok(());
        }
        let transaction = self.connection.unchecked_transaction()?;
        {
            let mut update = transaction.prepare_cached(
                "UPDATE files SET quick_hash = ?4, full_hash = ?5,
                     content_type = ifnull(?6, content_type)
                 WHERE id = ?1 AND size = ?2 AND modified_ns IS ?3",
            )?;
            for found in self.found.drain(..) {
                update.execute((
                    found.id,
                    found.size,
                    found.modified_ns,
                    found.quick,
                    found.full,
                    found.content_type,
                ))?;
            }
        }
        Ok(transaction.commit()?)
    }
}

fn open_checked(
    path: &Path,
    size: i64,
    modified_ns: Option<i64>,
    file_id: Option<&[u8]>,
) -> std::result::Result<(File, Facts), Problem> {
    let (file, real) = platform::open_to_read(path)?;
    let facts = platform::facts(&file)?;
    // The system's own answer to where this is. It differs if any part of the path is now a link.
    if !same(&real, path) || facts.kind != Kind::File {
        return Err(Problem::Skip("changed"));
    }
    if platform::is_cloud_only(facts.attributes) {
        return Err(Problem::Skip("cloud_only"));
    }
    let replaced =
        matches!((file_id, &facts.file_id), (Some(before), Some(now)) if before != now.as_slice());
    if replaced || facts.size != size || facts.modified_ns != modified_ns {
        return Err(Problem::Skip("changed"));
    }
    Ok((file, facts))
}

/// What reading the start of one file needs. Loaded first, so the index is free while the disk is slow.
pub struct Peek {
    root: PathBuf,
    volume: Option<String>,
    place: PathBuf,
    size: i64,
    modified_ns: Option<i64>,
    file_id: Option<Vec<u8>>,
    extension: String,
    known: Option<String>,
}

impl Peek {
    pub fn load(connection: &Connection, file: i64) -> Result<Option<Self>> {
        let mut select = connection.prepare_cached(&format!(
            "SELECT r.path, r.volume_id, d.rel_path, d.rel_raw, f.name, f.name_raw, f.size,
                    f.modified_ns, f.file_id, f.ext, f.content_type
             FROM {PLACED} WHERE f.id = ?1 AND f.missing_ns IS NULL"
        ))?;
        let peek = select.query_row([file], |row| {
            let stored = |text: usize, raw: usize| -> rusqlite::Result<PathBuf> {
                let raw: Option<Vec<u8>> = row.get(raw)?;
                let text: String = row.get(text)?;
                Ok(platform::stored_path(&text, raw.as_deref()))
            };
            Ok(Self {
                root: row.get::<_, String>(0)?.into(),
                volume: row.get(1)?,
                place: stored(2, 3)?.join(stored(4, 5)?),
                size: row.get(6)?,
                modified_ns: row.get(7)?,
                file_id: row.get(8)?,
                extension: row.get(9)?,
                known: row.get(10)?,
            })
        });
        Ok(peek.optional()?)
    }

    pub fn known(&self) -> Option<&str> {
        self.known.as_deref()
    }

    /// The type that the contents show, when the name says otherwise.
    pub fn surprise(&self, found: Option<&str>) -> Option<String> {
        content::surprise(&self.extension, found).map(str::to_owned)
    }

    /// Reads the first few KiB. `None` when the file cannot be read or is no longer the one listed.
    pub fn look(&self) -> Option<&'static str> {
        let root = policy::check_root(&self.root, self.volume.as_deref()).ok()?;
        let (file, _) = open_checked(
            &root.join(&self.place),
            self.size,
            self.modified_ns,
            self.file_id.as_deref(),
        )
        .ok()?;
        let mut head = Vec::with_capacity(content::HEAD);
        file.take(content::HEAD as u64)
            .read_to_end(&mut head)
            .ok()?;
        Some(content::detect(&head))
    }

    pub fn store(&self, connection: &Connection, file: i64, found: &str) -> Result<()> {
        connection.execute(
            "UPDATE files SET content_type = ?4 WHERE id = ?1 AND size = ?2 AND modified_ns IS ?3",
            (file, self.size, self.modified_ns, found),
        )?;
        Ok(())
    }
}

/// Every group of files with the same contents: its first file, size, and number of real files.
fn groups() -> String {
    format!(
        "SELECT min(f.id) AS id, f.size AS size, count(DISTINCT {IDENTITY}) AS copies
         FROM {PLACED}
         WHERE f.full_hash IN (SELECT full_hash FROM files WHERE full_hash IS NOT NULL
                               GROUP BY full_hash HAVING count(*) > 1)
             AND f.missing_ns IS NULL AND r.status <> 'unavailable'
         GROUP BY f.full_hash HAVING copies > 1"
    )
}

pub fn summary(connection: &Connection) -> Result<DuplicateSummary> {
    let moment = connection.unchecked_transaction()?;
    let checked: Option<i64> = moment.query_row(
        "SELECT max(finished_ns) FROM scan_jobs WHERE kind = 'copies' AND state = 'completed'",
        [],
        |row| row.get(0),
    )?;
    let outdated = moment.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM {PLACED} WHERE f.quick_hash IS NULL AND {})",
            worth_comparing()
        ),
        [],
        |row| row.get(0),
    )?;
    let not_connected = moment.query_row(
        "SELECT count(*) FROM scan_roots WHERE status = 'unavailable'",
        [],
        |row| row.get(0),
    )?;
    let (groups, extra_bytes) = moment.query_row(
        &format!(
            "SELECT count(*), ifnull(sum((copies - 1) * size), 0) FROM ({})",
            groups()
        ),
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(DuplicateSummary {
        checked_ms: checked.map(|ns| ns.div_euclid(1_000_000)),
        outdated,
        groups,
        extra_bytes,
        not_connected,
    })
}

/// Most extra space first.
pub fn list_groups(connection: &Connection, start: i64) -> Result<Page<DuplicateGroup>> {
    let mut items = connection
        .prepare_cached(&format!(
            "SELECT g.id, f.name, f.ext, g.size, g.copies, (g.copies - 1) * g.size AS extra
             FROM ({}) g JOIN files f ON f.id = g.id
             ORDER BY extra DESC, g.id LIMIT ?1 OFFSET ?2",
            groups()
        ))?
        .query_map((PAGE + 1, start), |row| {
            Ok(DuplicateGroup {
                file_id: row.get(0)?,
                name: row.get(1)?,
                extension: row.get(2)?,
                size: row.get(3)?,
                copies: row.get(4)?,
                extra_bytes: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = items.len() as i64 > PAGE;
    items.truncate(PAGE as usize);
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + PAGE).to_string()),
    })
}

/// Every place that holds the same contents as this file, the file itself included.
pub fn list_copies(connection: &Connection, file: i64, start: i64) -> Result<Page<CopyRow>> {
    let mut items = connection
        .prepare_cached(&format!(
            "SELECT f.id, f.name, r.path, d.rel_path, f.modified_ns,
                    row_number() OVER (PARTITION BY {IDENTITY} ORDER BY f.id) > 1
             FROM {PLACED}
             WHERE f.full_hash = (SELECT full_hash FROM files WHERE id = ?1)
                 AND f.missing_ns IS NULL AND r.status <> 'unavailable'
             ORDER BY f.id LIMIT ?2 OFFSET ?3"
        ))?
        .query_map((file, PAGE + 1, start), |row| {
            let (root, relative): (String, String) = (row.get(2)?, row.get(3)?);
            Ok(CopyRow {
                id: row.get(0)?,
                name: row.get(1)?,
                display_folder: platform::display_folder(&root, &relative),
                modified_ms: row
                    .get::<_, Option<i64>>(4)?
                    .map(|ns| ns.div_euclid(1_000_000)),
                same_file: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = items.len() as i64 > PAGE;
    items.truncate(PAGE as usize);
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + PAGE).to_string()),
    })
}

/// How many other real files have the same contents, as far as is known.
pub fn count_others(connection: &Connection, file: i64) -> Result<i64> {
    let count: i64 = connection
        .prepare_cached(&format!(
            "SELECT count(DISTINCT {IDENTITY}) FROM {PLACED}
             WHERE f.full_hash = (SELECT full_hash FROM files WHERE id = ?1)
                 AND f.missing_ns IS NULL AND r.status <> 'unavailable'"
        ))?
        .query_row([file], |row| row.get(0))?;
    Ok((count - 1).max(0))
}
