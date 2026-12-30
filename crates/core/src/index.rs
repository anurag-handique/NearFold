//! One open index: folders, scans, search and settings.

use crate::copies::{self, Compare, Peek};
use crate::db;
use crate::error::{Error, ErrorCode, Result};
use crate::log::{Event, Log};
use crate::opening;
use crate::platform;
use crate::policy::{self, ExclusionKind, Policy, SystemFolders};
use crate::scanner::{self, Control, Scan, Wish, lock};
use crate::search;
use crate::settings;
use crate::storage;
use crate::types::{
    CopyRow, DuplicateGroup, DuplicateSummary, Exclusion, FileDetails, FileRow, JobKind, JobState,
    Page, PrivacyStatus, Root, RootStatus, ScanError, ScanJob, SearchQuery, WindowPlace,
};
use rusqlite::{Connection, OptionalExtension, Row};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

const PAGE: i64 = 100;

struct Active {
    job: i64,
    /// `None` when the job is about every folder.
    root: Option<i64>,
    control: Arc<Control>,
    thread: Option<JoinHandle<()>>,
}

pub struct Index {
    path: PathBuf,
    data: PathBuf,
    system: SystemFolders,
    /// For everything except searching and scanning, which have their own connections.
    main: Mutex<Connection>,
    reader: Mutex<Connection>,
    active: Mutex<Option<Active>>,
    waiting: Arc<AtomicUsize>,
    /// Damage found while the index was in use.
    pub(crate) damaged: Arc<AtomicBool>,
    log: Arc<Log>,
}

impl Index {
    /// `data` is Nearfold's own folder and must exist.
    pub(crate) fn open(data: &Path, system: SystemFolders, log: Arc<Log>) -> Result<Self> {
        let path = data.join("index.db");
        let main = db::open(&path)?;
        let new: bool = main.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM app_settings WHERE key = 'index.ready')",
            [],
            |row| row.get(0),
        )?;
        if new {
            let transaction = main.unchecked_transaction()?;
            policy::add_defaults(&transaction)?;
            transaction.execute("INSERT INTO app_settings VALUES ('index.ready', 'yes')", [])?;
            transaction.commit()?;
        }
        // Whatever was running when the app last stopped did not finish.
        main.execute_batch(
            "UPDATE scan_jobs SET state = 'interrupted' WHERE state IN ('running', 'paused');
             UPDATE scan_roots SET status = 'ready' WHERE status IN ('scanning', 'paused');",
        )?;
        log.set_redact(settings::is_on(&main, settings::REDACT_LOGS)?);
        let reader = db::connect(&path)?;
        search::prepare(&reader)?;
        log.write(Event::Opened);
        Ok(Self {
            path,
            data: data.to_path_buf(),
            system,
            main: Mutex::new(main),
            reader: Mutex::new(reader),
            active: Mutex::new(None),
            waiting: Arc::default(),
            damaged: Arc::default(),
            log,
        })
    }

    /// Runs a change, asking a running scan to make room for it.
    fn change<T>(&self, action: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        struct Waiting<'a>(&'a AtomicUsize);
        impl Drop for Waiting<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Release);
            }
        }
        self.waiting.fetch_add(1, Ordering::Release);
        let _waiting = Waiting(&self.waiting);
        action(&lock(&self.main))
    }

    // Folders

    /// Approves a folder. The path comes from the system's folder picker, never from the interface.
    pub fn add_root(&self, chosen: &Path) -> Result<Root> {
        let id = self.change(|connection| {
            let existing: Vec<String> = connection
                .prepare("SELECT path FROM scan_roots")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let approved = policy::approve_root(chosen, &existing, &self.system, &self.data)?;
            if approved.to_str().is_none() {
                return Err(Error::invalid(
                    "That folder's name has characters Nearfold cannot use.",
                ));
            }
            let path = platform::display_path(&approved);
            let volume = platform::volume_id(&approved)?;
            connection.execute(
                "INSERT INTO scan_roots (path, volume_id, added_ns) VALUES (?1, ?2, ?3)",
                (&path, volume, platform::now_ns()),
            )?;
            let id = connection.last_insert_rowid();
            self.log.write(Event::RootAdded {
                root: id,
                path: &path,
            });
            Ok(id)
        })?;
        self.root(id)
    }

    fn root(&self, id: i64) -> Result<Root> {
        self.list_roots()?
            .into_iter()
            .find(|root| root.id == id)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is not in Nearfold."))
    }

    pub fn list_roots(&self) -> Result<Vec<Root>> {
        let connection = lock(&self.reader);
        let mut select = connection.prepare_cached(
            "SELECT r.id, r.path, r.status, r.last_scan_ns,
                    (SELECT count(*) FROM directories d JOIN files f ON f.dir_id = d.id
                     WHERE d.root_id = r.id AND f.missing_ns IS NULL)
             FROM scan_roots r ORDER BY r.path COLLATE NOCASE",
        )?;
        let rows = select.query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                display_path: row.get(1)?,
                status: match row.get::<_, String>(2)?.as_str() {
                    "scanning" => RootStatus::Scanning,
                    "paused" => RootStatus::Paused,
                    "unavailable" => RootStatus::Unavailable,
                    _ => RootStatus::Ready,
                },
                last_scan_ms: row.get::<_, Option<i64>>(3)?.map(to_ms),
                files: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets a folder. Its files are not touched.
    pub fn remove_root(&self, id: i64) -> Result<()> {
        let active = lock(&self.active);
        if let Some(active) = running(&active)
            && active.root.is_none_or(|root| root == id)
        {
            return Err(Error::new(
                ErrorCode::AlreadyRunning,
                match active.root {
                    Some(_) => "This folder is being scanned. Cancel the scan first.",
                    None => "Nearfold is finding copies. Cancel that first.",
                },
            ));
        }
        self.change(|connection| {
            let transaction = connection.unchecked_transaction()?;
            if transaction.execute("DELETE FROM scan_roots WHERE id = ?1", [id])? == 0 {
                return Err(Error::new(
                    ErrorCode::NotFound,
                    "That folder is not in Nearfold.",
                ));
            }
            transaction.commit()?;
            Ok(())
        })?;
        self.log.write(Event::RootRemoved { root: id });
        Ok(())
    }

    pub fn list_exclusions(&self) -> Result<Vec<Exclusion>> {
        policy::list_exclusions(&lock(&self.reader))
    }

    /// Takes effect at the next scan.
    pub fn add_exclusion(
        &self,
        root: Option<i64>,
        kind: ExclusionKind,
        pattern: &str,
    ) -> Result<Exclusion> {
        let pattern = policy::clean_pattern(kind, pattern)?;
        if let Some(root) = root {
            self.root(root)?;
        }
        self.change(|connection| {
            let known = policy::list_exclusions(connection)?;
            if known.iter().any(|rule| {
                (rule.root_id, rule.kind) == (root, kind)
                    && platform::compare_key(&rule.pattern) == platform::compare_key(&pattern)
            }) {
                return Err(Error::invalid("That is already skipped."));
            }
            connection.execute(
                "INSERT INTO exclusions (root_id, kind, pattern) VALUES (?1, ?2, ?3)",
                (root, kind.as_str(), &pattern),
            )?;
            Ok(Exclusion {
                id: connection.last_insert_rowid(),
                root_id: root,
                kind,
                pattern,
            })
        })
    }

    pub fn remove_exclusion(&self, id: i64) -> Result<()> {
        self.change(|connection| {
            match connection.execute("DELETE FROM exclusions WHERE id = ?1", [id])? {
                0 => Err(Error::new(
                    ErrorCode::NotFound,
                    "That skip rule no longer exists.",
                )),
                _ => Ok(()),
            }
        })
    }

    // Scans

    /// Starts in the background and returns at once. One scan runs at a time.
    pub fn start_scan(&self, root: i64) -> Result<ScanJob> {
        let mut active = lock(&self.active);
        if running(&active).is_some() {
            return Err(busy());
        }
        let (scan, job) = self.change(|connection| {
            let (path, volume): (String, Option<String>) = connection
                .query_row(
                    "SELECT path, volume_id FROM scan_roots WHERE id = ?1",
                    [root],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| {
                    Error::new(ErrorCode::NotFound, "That folder is not in Nearfold.")
                })?;
            let policy = Policy::load(connection, root, &self.system, &self.data)?;
            let transaction = connection.unchecked_transaction()?;
            transaction.execute(
                "INSERT INTO scan_jobs (root_id, state, started_ns) VALUES (?1, 'running', ?2)",
                (root, platform::now_ns()),
            )?;
            let id = transaction.last_insert_rowid();
            transaction.execute(
                "UPDATE scan_roots SET status = 'scanning' WHERE id = ?1",
                [root],
            )?;
            let job =
                transaction.query_row("SELECT * FROM scan_jobs WHERE id = ?1", [id], read_job)?;
            transaction.commit()?;
            let scan = Scan {
                index: self.path.clone(),
                job: id,
                root,
                root_path: path.into(),
                volume,
                policy,
                control: Arc::new(Control::new()),
                waiting: Arc::clone(&self.waiting),
                damaged: Arc::clone(&self.damaged),
                log: Arc::clone(&self.log),
            };
            Ok((scan, job))
        })?;
        let control = Arc::clone(&scan.control);
        let id = scan.job;
        let thread = std::thread::Builder::new()
            .name("scan".into())
            .spawn(move || scanner::run(&scan))?;
        *active = Some(Active {
            job: id,
            root: Some(root),
            control,
            thread: Some(thread),
        });
        Ok(job)
    }

    /// Finds exact copies in every folder, in the background. Goes on where an earlier try stopped.
    pub fn find_duplicates(&self) -> Result<ScanJob> {
        let mut active = lock(&self.active);
        if running(&active).is_some() {
            return Err(busy());
        }
        let job = self.change(|connection| {
            let first: Option<i64> =
                connection.query_row("SELECT min(id) FROM scan_roots", [], |row| row.get(0))?;
            let first =
                first.ok_or_else(|| Error::new(ErrorCode::NotFound, "Add a folder first."))?;
            connection.execute(
                "INSERT INTO scan_jobs (root_id, kind, state, started_ns)
                 VALUES (?1, 'copies', 'running', ?2)",
                (first, platform::now_ns()),
            )?;
            let id = connection.last_insert_rowid();
            Ok(connection.query_row("SELECT * FROM scan_jobs WHERE id = ?1", [id], read_job)?)
        })?;
        let control = Arc::new(Control::new());
        let compare = Compare {
            index: self.path.clone(),
            job: job.id,
            control: Arc::clone(&control),
            waiting: Arc::clone(&self.waiting),
            damaged: Arc::clone(&self.damaged),
            log: Arc::clone(&self.log),
        };
        let thread = std::thread::Builder::new()
            .name("copies".into())
            .spawn(move || copies::run(&compare))?;
        *active = Some(Active {
            job: job.id,
            root: None,
            control,
            thread: Some(thread),
        });
        Ok(job)
    }

    pub fn pause_scan(&self, job: i64) -> Result<ScanJob> {
        self.ask(job, Wish::Pause)
    }

    pub fn resume_scan(&self, job: i64) -> Result<ScanJob> {
        self.ask(job, Wish::Run)
    }

    /// Keeps what was found so far. Nothing is marked as missing.
    pub fn cancel_scan(&self, job: i64) -> Result<ScanJob> {
        self.ask(job, Wish::Cancel)
    }

    /// Asking about a scan that has already ended changes nothing and returns how it ended.
    fn ask(&self, job: i64, wish: Wish) -> Result<ScanJob> {
        if let Some(active) = lock(&self.active)
            .as_ref()
            .filter(|active| active.job == job)
        {
            active.control.ask(wish);
        }
        self.scan_job(job)
    }

    pub fn scan_job(&self, id: i64) -> Result<ScanJob> {
        let active = lock(&self.active);
        let live = running(&active);
        let job = lock(&self.reader)
            .query_row("SELECT * FROM scan_jobs WHERE id = ?1", [id], read_job)
            .optional()?
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "That scan is no longer listed."))?;
        Ok(with_progress(job, live))
    }

    /// Newest first.
    pub fn list_scan_jobs(&self, cursor: Option<&str>) -> Result<Page<ScanJob>> {
        let before = parse_cursor(cursor)?.unwrap_or(i64::MAX);
        let active = lock(&self.active);
        let live = running(&active);
        let jobs = lock(&self.reader)
            .prepare_cached("SELECT * FROM scan_jobs WHERE id < ?1 ORDER BY id DESC LIMIT ?2")?
            .query_map((before, PAGE + 1), read_job)?
            .map(|job| job.map(|job| with_progress(job, live)))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(page(jobs, |job| job.id))
    }

    /// What a scan left out, and why, in the order it was met.
    pub fn list_scan_errors(&self, job: i64, cursor: Option<&str>) -> Result<Page<ScanError>> {
        let after = parse_cursor(cursor)?.unwrap_or(0);
        let errors = lock(&self.reader)
            .prepare_cached(
                "SELECT id, path, reason FROM scan_errors
                 WHERE job_id = ?1 AND id > ?2 ORDER BY id LIMIT ?3",
            )?
            .query_map((job, after, PAGE + 1), |row| {
                Ok(ScanError {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    reason: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(page(errors, |error| error.id))
    }

    // Search, settings and privacy

    pub fn search_files(&self, query: &SearchQuery) -> Result<Page<FileRow>> {
        search::search(&lock(&self.reader), query)
    }

    pub fn get_file(&self, id: i64) -> Result<FileDetails> {
        search::details(&lock(&self.reader), id)?.ok_or_else(opening::gone)
    }

    pub fn duplicate_summary(&self) -> Result<DuplicateSummary> {
        copies::summary(&lock(&self.reader))
    }

    pub fn list_duplicate_groups(&self, cursor: Option<&str>) -> Result<Page<DuplicateGroup>> {
        copies::list_groups(&lock(&self.reader), start(cursor)?)
    }

    /// Every place with the same contents as this file, the file itself included.
    pub fn list_copies(&self, file: i64, cursor: Option<&str>) -> Result<Page<CopyRow>> {
        copies::list_copies(&lock(&self.reader), file, start(cursor)?)
    }

    pub(crate) fn storage(&self) -> Result<storage::Totals> {
        storage::read(&lock(&self.reader))
    }

    pub(crate) fn peek(&self, file: i64) -> Result<Peek> {
        Peek::load(&lock(&self.reader), file)?.ok_or_else(opening::gone)
    }

    pub(crate) fn store_type(&self, peek: &Peek, file: i64, found: &str) -> Result<()> {
        self.change(|connection| peek.store(connection, file, found))
    }

    pub(crate) fn place_of(&self, id: i64) -> Result<opening::Place> {
        opening::Place::load(&lock(&self.reader), id)
    }

    /// Every setting this version supports.
    pub fn get_settings(&self) -> Result<BTreeMap<&'static str, String>> {
        settings::all(&lock(&self.reader))
    }

    /// Refuses unknown keys and values. Scan settings apply to the next scan.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<BTreeMap<&'static str, String>> {
        self.change(|connection| {
            let transaction = connection.unchecked_transaction()?;
            settings::set(&transaction, key, value)?;
            Ok(transaction.commit()?)
        })?;
        if key == settings::REDACT_LOGS {
            self.log.set_redact(value == "on");
        }
        self.get_settings()
    }

    /// Where to put the window, unless the person turned that off.
    pub fn window_place(&self) -> Result<Option<WindowPlace>> {
        settings::window_place(&lock(&self.reader))
    }

    pub fn set_window_place(&self, place: &WindowPlace) -> Result<()> {
        self.change(|connection| settings::set_window_place(connection, place))
    }

    pub fn privacy_status(&self) -> PrivacyStatus {
        let size = |suffix: &str| {
            std::fs::metadata(self.data.join(format!("index.db{suffix}")))
                .map_or(0, |metadata| metadata.len())
        };
        PrivacyStatus {
            index_path: platform::display_path(&self.path),
            index_bytes: size("") + size("-wal") + size("-shm"),
            log_path: platform::display_path(self.log.path()),
            encrypted: false,
            network_features: Vec::new(),
        }
    }
}

impl Drop for Index {
    /// Closing the app stops a scan at the next safe point; the next scan picks up from there.
    fn drop(&mut self) {
        if let Some(active) = lock(&self.active).as_mut() {
            active.control.ask(Wish::Interrupt);
            if let Some(thread) = active.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

fn running(active: &Option<Active>) -> Option<&Active> {
    active
        .as_ref()
        .filter(|active| !active.control.finished.load(Ordering::Acquire))
}

fn busy() -> Error {
    Error::new(
        ErrorCode::AlreadyRunning,
        "Nearfold is already scanning or finding copies.",
    )
}

/// Where a page of a list that has no lasting order starts.
fn start(cursor: Option<&str>) -> Result<i64> {
    Ok(parse_cursor(cursor)?.unwrap_or(0).max(0))
}

fn to_ms(ns: i64) -> i64 {
    ns.div_euclid(1_000_000)
}

fn read_job(row: &Row<'_>) -> rusqlite::Result<ScanJob> {
    let copies = row.get::<_, String>("kind")? == "copies";
    Ok(ScanJob {
        id: row.get("id")?,
        kind: if copies {
            JobKind::Copies
        } else {
            JobKind::Scan
        },
        files_total: None,
        root_id: if copies { 0 } else { row.get("root_id")? },
        state: match row.get::<_, String>("state")?.as_str() {
            "running" => JobState::Running,
            "paused" => JobState::Paused,
            "completed" => JobState::Completed,
            "cancelled" => JobState::Cancelled,
            "failed" => JobState::Failed,
            _ => JobState::Interrupted,
        },
        files_seen: row.get("files_seen")?,
        bytes_seen: row.get("bytes_seen")?,
        errors: row.get("errors")?,
        started_ms: to_ms(row.get("started_ns")?),
        finished_ms: row.get::<_, Option<i64>>("finished_ns")?.map(to_ms),
        current_folder: None,
    })
}

/// The index holds the result; a running scan's numbers live in memory. A scan counts as running
/// until its thread is done, so that a new one can start as soon as this says it ended.
///
/// `live` must be looked up before the job is read: the other way round, a scan that ends in between
/// would seem to have stopped without a result.
fn with_progress(mut job: ScanJob, live: Option<&Active>) -> ScanJob {
    if let Some(active) = live.filter(|active| active.job == job.id) {
        let control = &active.control;
        job.state = match control.wish() {
            Wish::Pause => JobState::Paused,
            _ => JobState::Running,
        };
        job.files_seen = control.files.load(Ordering::Relaxed);
        job.files_total = Some(control.total.load(Ordering::Relaxed)).filter(|total| *total >= 0);
        job.bytes_seen = control.bytes.load(Ordering::Relaxed);
        job.errors = control.skipped.load(Ordering::Relaxed);
        job.finished_ms = None;
        job.current_folder = active.root.map(|_| lock(&control.folder).clone());
    } else if matches!(job.state, JobState::Running | JobState::Paused) {
        // It ended without being able to record how.
        job.state = JobState::Interrupted;
    }
    job
}

fn parse_cursor(cursor: Option<&str>) -> Result<Option<i64>> {
    cursor
        .map(|cursor| {
            cursor
                .parse()
                .map_err(|_| Error::invalid("The next page could not be found."))
        })
        .transpose()
}

/// Expects one item more than a page when there is another page.
fn page<T>(mut items: Vec<T>, id: impl Fn(&T) -> i64) -> Page<T> {
    let more = items.len() as i64 > PAGE;
    items.truncate(PAGE as usize);
    Page {
        next_cursor: if more {
            items.last().map(|item| id(item).to_string())
        } else {
            None
        },
        items,
    }
}
