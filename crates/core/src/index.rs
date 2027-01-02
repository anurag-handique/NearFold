//! One open index: folders, scans, search and settings.

use crate::automatic;
use crate::compare;
use crate::copies::{self, Peek};
use crate::db;
use crate::empty;
use crate::engine::Parts;
use crate::error::{Error, ErrorCode, Result};
use crate::file_rules;
use crate::groups;
use crate::insights;
use crate::jobs::{Active, Origin, Queue, running};
use crate::log::{Event, Log};
use crate::meaning::{self, MeaningModel};
use crate::opening;
use crate::organise::{self, Draft};
use crate::platform;
use crate::policy::{self, ExclusionKind, SystemFolders};
use crate::recent;
use crate::saved;
use crate::scanner::{Pace, Wish, lock};
use crate::search;
use crate::settings;
use crate::similar;
use crate::storage;
use crate::texts::{self, DocumentReader};
use crate::transfer::{self, Import};
use crate::types::{
    AddedRoots, AutomaticStatus, Comparison, ContentHit, CopyRow, DuplicateGroup, DuplicateSummary,
    Exclusion, FileDates, FileDetails, FileGroup, FileRow, FileRules, FormerPlace, FoundText,
    GroupFile, GroupKind, ImportPreview, JobKind, JobState, KnownWord, LooseFolder, MeaningSummary,
    Page, PrivacyStatus, PrivateFolder, RecentFiles, RefusedRoot, Root, RootStatus, RuleChoices,
    RuleFolder, SavedChoices, SavedSearch, ScanError, ScanJob, SearchQuery, SimilarGroup, SortBy,
    StorageHistory, SuggestionEntry, TextPage, TextSummary, WindowPlace, Within,
};
use neofile_storage_insights::cleanup::{Kind as SuggestionKind, Suggestion};
use neofile_storage_insights::map::{Level as SpaceLevel, SpaceMap};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const PAGE: i64 = 100;

pub struct Index {
    /// Dropped first, so that no job runs when the connections close.
    queue: Queue,
    /// For everything except searching and jobs, which have their own connections.
    main: Mutex<Connection>,
    reader: Mutex<Connection>,
    log: Arc<Log>,
}

impl Index {
    /// `data` is Neofile's own folder and must exist.
    pub(crate) fn open(
        data: &Path,
        system: SystemFolders,
        parts: Parts,
        log: Arc<Log>,
    ) -> Result<Self> {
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
        log.set_redact(settings::is_on(&main, settings::REDACT_LOGS)?);
        let reader = db::connect(&path)?;
        search::prepare(&reader)?;
        search::prepare_words(&reader)?;
        log.write(Event::Opened);
        let pace = Pace::new(settings::limits(&main)?, parts.look.clone());
        let queue = Queue::open(
            &main,
            path,
            data.to_path_buf(),
            system,
            pace,
            parts,
            Arc::clone(&log),
        )?;
        Ok(Self {
            queue,
            main: Mutex::new(main),
            reader: Mutex::new(reader),
            log,
        })
    }

    fn active(&self) -> &Mutex<Option<Active>> {
        &self.queue.shared.active
    }

    pub(crate) fn damaged(&self) -> &AtomicBool {
        &self.queue.shared.damaged
    }

    /// Runs a change, asking a running scan to make room for it.
    /// Reads on the connection that does not write.
    pub(crate) fn read_with<T>(&self, action: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        action(&lock(&self.reader))
    }

    pub(crate) fn change<T>(&self, action: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let _room = self.queue.shared.make_room();
        action(&lock(&self.main))
    }

    // Folders

    /// Approves a folder. The path comes from the system's folder picker, never from the interface.
    pub fn add_root(&self, chosen: &Path) -> Result<Root> {
        self.root(self.insert_root(chosen)?)
    }

    /// Approves each of the folders that were picked together, and says why one was refused.
    pub fn add_roots(&self, chosen: &[PathBuf]) -> Result<AddedRoots> {
        let mut ids = Vec::new();
        let mut refused = Vec::new();
        for folder in chosen {
            match self.insert_root(folder) {
                Ok(id) => ids.push(id),
                Err(error) => refused.push(RefusedRoot {
                    name: folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                    message: error.message,
                }),
            }
        }
        // Read once, because it counts the files of every folder.
        let mut added = self.list_roots()?;
        added.retain(|root| ids.contains(&root.id));
        Ok(AddedRoots { added, refused })
    }

    fn insert_root(&self, chosen: &Path) -> Result<i64> {
        let shared = &self.queue.shared;
        self.change(|connection| {
            let existing: Vec<String> = connection
                .prepare("SELECT path FROM scan_roots")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let approved = policy::approve_root(chosen, &existing, &shared.system, &shared.data)?;
            policy::check_only(&approved, shared.only.as_deref())?;
            if approved.to_str().is_none() {
                return Err(Error::invalid(
                    "That folder's name has characters Neofile cannot use.",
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
        })
    }

    fn root(&self, id: i64) -> Result<Root> {
        self.list_roots()?
            .into_iter()
            .find(|root| root.id == id)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is not in Neofile."))
    }

    pub fn list_roots(&self) -> Result<Vec<Root>> {
        let connection = lock(&self.reader);
        let mut select = connection.prepare_cached(
            "SELECT r.id, r.path, r.status, r.last_scan_ns,
                    (SELECT count(*) FROM directories d JOIN files f ON f.dir_id = d.id
                     WHERE d.root_id = r.id AND f.missing_ns IS NULL), r.watched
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
                watched: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets a folder. Its files are not touched.
    pub fn remove_root(&self, id: i64) -> Result<()> {
        let active = lock(self.active());
        if let Some(active) = running(&active)
            && active.root.is_none_or(|root| root == id)
        {
            return Err(Error::new(
                ErrorCode::AlreadyRunning,
                match active.kind {
                    JobKind::Scan => "This folder is being scanned. Cancel the scan first.",
                    JobKind::Copies => "Neofile is finding copies. Cancel that first.",
                    JobKind::Texts => "Neofile is reading documents. Cancel that first.",
                    JobKind::Meaning => {
                        "Neofile is preparing search by meaning. Cancel that first."
                    }
                    JobKind::Moves => {
                        "Files in this folder are being moved. Wait until that has finished."
                    }
                },
            ));
        }
        self.change(|connection| {
            let transaction =
                Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
            // Jobs about every folder are only kept under this one, so they move to another.
            transaction.execute(
                "UPDATE scan_jobs SET root_id = other.id
                 FROM (SELECT min(id) AS id FROM scan_roots WHERE id <> ?1) AS other
                 WHERE root_id = ?1 AND kind <> 'scan' AND other.id IS NOT NULL",
                [id],
            )?;
            groups::forget_root(&transaction, id)?;
            if transaction.execute("DELETE FROM scan_roots WHERE id = ?1", [id])? == 0 {
                return Err(Error::new(
                    ErrorCode::NotFound,
                    "That folder is not in Neofile.",
                ));
            }
            transaction.commit()?;
            Ok(())
        })?;
        // Its measurements go at once, not only after the next scan.
        self.queue.shared.record_history(&lock(&self.reader));
        self.log.write(Event::RootRemoved { root: id });
        self.queue.shared.automatic.reload();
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
            let id = connection.last_insert_rowid();
            // The lists of recent and former places must not go on naming what is skipped now.
            recent::forget_hidden(connection, &self.queue.shared.system)?;
            Ok(Exclusion {
                id,
                root_id: root,
                kind,
                pattern,
            })
        })
        .inspect(|_| self.queue.shared.automatic.reload())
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
        .inspect(|()| self.queue.shared.automatic.reload())
    }

    // Scans that start by themselves, and what comes from them

    /// Has a folder scanned by itself when something in it changes.
    pub fn set_watched(&self, id: i64, on: bool) -> Result<Root> {
        self.change(|connection| {
            connection.execute("UPDATE scan_roots SET watched = ?2 WHERE id = ?1", (id, on))?;
            Ok(())
        })?;
        self.queue.shared.automatic.reload();
        self.root(id)
    }

    pub fn automatic_status(&self) -> Result<AutomaticStatus> {
        Ok(self.queue.shared.automatic.status())
    }

    /// No scan starts by itself for this many minutes, or until the person ends it when there is no number.
    /// One that runs is stopped.
    pub fn pause_automatic(&self, minutes: Option<u32>) -> Result<()> {
        if minutes.is_some_and(|minutes| !(1..=7 * 24 * 60).contains(&minutes)) {
            return Err(Error::invalid("Choose how long to pause."));
        }
        self.change_pause(|record, time| {
            neofile_schedule::pause(record, time, minutes.map(|minutes| i64::from(minutes) * 60));
        })
    }

    pub fn resume_automatic(&self) -> Result<()> {
        self.change_pause(|record, _| neofile_schedule::resume(record))
    }

    fn change_pause(
        &self,
        change: impl Fn(&mut neofile_schedule::Record, neofile_schedule::Time),
    ) -> Result<()> {
        let automatic = &self.queue.shared.automatic;
        self.change(|connection| {
            let time = automatic.time(connection)?;
            automatic::change_record(connection, |record| change(record, time))
        })?;
        automatic.ring();
        Ok(())
    }

    pub fn recent_files(&self) -> Result<RecentFiles> {
        recent::list(&self.own_reader()?, &self.queue.shared.system)
    }

    /// When the app closes, and once more when it opens.
    pub(crate) fn clear_if_wanted(&self) -> Result<()> {
        self.change(settings::clear_if_wanted)
    }

    /// One setting as it is stored, or none while it is at its default.
    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>> {
        settings::read(&lock(&self.reader), key)
    }

    pub fn forget_opened_files(&self) -> Result<()> {
        self.change(recent::forget_opened)
    }

    pub fn list_private_folders(&self) -> Result<Vec<PrivateFolder>> {
        recent::private_folders(&lock(&self.reader))
    }

    /// Leaves a folder out of recent files, and forgets what was opened in it. The path comes from the
    /// system's folder picker, never from the interface.
    pub fn add_private_folder(&self, chosen: &Path) -> Result<()> {
        self.change(|connection| recent::add_private(connection, &self.queue.shared.system, chosen))
    }

    pub fn remove_private_folder(&self, id: i64) -> Result<()> {
        self.change(|connection| recent::remove_private(connection, id))
    }

    pub(crate) fn opened(&self, file: i64) -> Result<()> {
        let system = &self.queue.shared.system;
        self.change(|connection| recent::opened(connection, system, file))
    }

    /// Where files with such a name were, and where they may be now.
    pub fn where_is(&self, text: &str) -> Result<Vec<FormerPlace>> {
        if text.trim().is_empty() || text.chars().count() > 200 {
            return Err(Error::invalid("Enter a part of the file's name."));
        }
        recent::where_is(&self.own_reader()?, text)
    }

    // File rules

    pub fn list_rules(&self) -> Result<FileRules> {
        file_rules::list(&lock(&self.reader))
    }

    pub fn rule_folders(&self) -> Result<Vec<RuleFolder>> {
        file_rules::folders(&self.own_reader()?)
    }

    /// A new rule, or a changed one, is off.
    pub fn save_rule(&self, id: Option<i64>, choices: &RuleChoices) -> Result<i64> {
        self.change(|connection| file_rules::keep(connection, id, choices))
    }

    pub fn delete_rule(&self, id: i64) -> Result<()> {
        self.change(|connection| file_rules::delete(connection, id))
    }

    pub fn turn_rule_off(&self, id: i64) -> Result<()> {
        self.change(|connection| file_rules::turn_off(connection, id))
    }

    pub(crate) fn turn_rule_on(&self, id: i64, preview: &neofile_rules::Preview) -> Result<()> {
        self.change(|connection| file_rules::turn_on(connection, id, preview))
    }

    /// Stops the rules from speaking of these files until they change again.
    pub fn dismiss_rule_files(&self, files: &[i64]) -> Result<()> {
        self.change(|connection| file_rules::dismiss(connection, files))
    }

    // Scans

    /// Scans a folder in the background and returns at once. Only one job runs at a time, so this one may
    /// have to wait. Asking again for the same folder gives the scan that is already there.
    pub fn start_scan(&self, root: i64) -> Result<ScanJob> {
        self.add_job(JobKind::Scan, Some(root))
    }

    /// Finds exact copies in every folder, in the background. Goes on where an earlier try stopped.
    pub fn find_duplicates(&self) -> Result<ScanJob> {
        self.add_job(JobKind::Copies, None)
    }

    /// Reads the text of documents that are new or changed, in the background. This also happens by itself
    /// after each scan.
    pub fn read_documents(&self) -> Result<ScanJob> {
        self.reads_documents()?;
        if !settings::is_on(&lock(&self.reader), settings::CONTENTS)? {
            return Err(Error::invalid("Switch on search inside documents first."));
        }
        self.add_job(JobKind::Texts, None)
    }

    /// Makes vectors for text that has none yet, in the background. This also happens by itself after documents
    /// were read.
    pub fn prepare_meaning(&self) -> Result<ScanJob> {
        let model = self.meaning()?;
        {
            let connection = lock(&self.reader);
            if !settings::is_on(&connection, settings::CONTENTS)?
                || !settings::is_on(&connection, settings::MEANING)?
            {
                return Err(Error::invalid("Switch on search by meaning first."));
            }
        }
        if model.name().is_none() {
            return Err(Error::invalid("Add a search model first."));
        }
        self.add_job(JobKind::Meaning, None)
    }

    /// The same, but only if there is something to do.
    pub fn prepare_meaning_if_needed(&self) -> Result<()> {
        if let Some(model) = &self.queue.shared.meaning
            && meaning::anything_to_do(&lock(&self.reader), &**model)?
        {
            self.add_job(JobKind::Meaning, None)?;
        }
        Ok(())
    }

    pub(crate) fn meaning(&self) -> Result<Arc<dyn MeaningModel>> {
        self.queue.shared.meaning.clone().ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                "This version of Neofile cannot search by meaning.",
            )
        })
    }

    /// `None` when this version cannot search by meaning, so that nothing about it is offered.
    pub fn meaning_summary(&self) -> Result<Option<MeaningSummary>> {
        let Some(model) = &self.queue.shared.meaning else {
            return Ok(None);
        };
        meaning::summary(&lock(&self.reader), &**model).map(Some)
    }

    /// The model, if it is switched on and at least some documents are ready.
    pub(crate) fn meaning_if_ready(&self) -> Result<Option<Arc<dyn MeaningModel>>> {
        let ready = self
            .meaning_summary()?
            .is_some_and(|summary| summary.on && summary.ready > 0);
        Ok(self.queue.shared.meaning.clone().filter(|_| ready))
    }

    pub(crate) fn search_meaning(
        &self,
        model: &dyn MeaningModel,
        wanted: &[f32],
        query: &SearchQuery,
    ) -> Result<Page<ContentHit>> {
        meaning::search(&lock(&self.reader), model, wanted, query)
    }

    /// The same words, with those that no document has replaced by what was probably meant.
    pub fn corrected(&self, words: &[String]) -> Result<Vec<String>> {
        let meant = texts::probably_meant(&lock(&self.reader), words)?;
        Ok(words
            .iter()
            .map(|word| {
                let found = meant.iter().find(|(other, _)| other == word);
                found
                    .and_then(|(_, meant)| meant.first())
                    .unwrap_or(word)
                    .clone()
            })
            .collect())
    }

    /// The words of a question, with how much each says and what was probably meant: "recepit" finds nothing.
    pub fn known_words(&self, words: &[String]) -> Result<Vec<KnownWord>> {
        texts::known_words(&lock(&self.reader), words)
    }

    pub(crate) fn text_for_question(
        &self,
        expression: Option<&str>,
        by_meaning: Option<(&dyn MeaningModel, &[f32])>,
        within: &Within,
        limit: usize,
    ) -> Result<Vec<FoundText>> {
        meaning::for_question(&lock(&self.reader), expression, by_meaning, within, limit)
    }

    pub(crate) fn documents(&self) -> Option<&Arc<dyn DocumentReader>> {
        self.queue.shared.reader.as_ref()
    }

    fn reads_documents(&self) -> Result<()> {
        match self.queue.shared.reader {
            Some(_) => Ok(()),
            None => Err(Error::new(
                ErrorCode::NotFound,
                "This version of Neofile does not read documents.",
            )),
        }
    }

    // Organising

    pub(crate) fn loose_folders(&self) -> Result<Vec<LooseFolder>> {
        organise::loose_folders(&lock(&self.reader))
    }

    pub(crate) fn plan(&self, id: i64, folder: i64, by: SortBy) -> Result<Draft> {
        organise::plan(&lock(&self.reader), id, folder, by)
    }

    /// Whether a job that moves files waits or runs.
    pub(crate) fn is_moving(&self) -> Result<bool> {
        let active = lock(self.active());
        if running(&active).is_some_and(|active| active.kind == JobKind::Moves) {
            return Ok(true);
        }
        Ok(lock(&self.reader).query_row(
            "SELECT EXISTS (SELECT 1 FROM scan_jobs WHERE kind = 'moves' AND state IN ('queued', 'paused'))",
            [],
            |row| row.get(0),
        )?)
    }

    /// Starts the job that does what the journal asks for. `root` is the approved folder's path.
    pub(crate) fn start_moves(&self, root: &str) -> Result<ScanJob> {
        let root = self
            .list_roots()?
            .into_iter()
            .find(|one| one.display_path == root)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::NotFound,
                    "That folder is not in Neofile any more. Add it again first.",
                )
            })?;
        policy::check_only(
            Path::new(&root.display_path),
            self.queue.shared.only.as_deref(),
        )?;
        self.add_job(JobKind::Moves, Some(root.id))
    }

    fn add_job(&self, kind: JobKind, root: Option<i64>) -> Result<ScanJob> {
        let id = {
            let mut active = lock(self.active());
            let shared = &self.queue.shared;
            self.change(|connection| {
                shared.add(&mut active, connection, kind, root, Origin::Person)
            })?
        };
        self.scan_job(id)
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

    /// Asking about a job that has already ended changes nothing and returns how it ended. A job that
    /// waits can only be cancelled.
    fn ask(&self, job: i64, wish: Wish) -> Result<ScanJob> {
        {
            let active = lock(self.active());
            if let Some(active) = active.as_ref().filter(|active| active.job == job) {
                active.control.ask(wish);
            } else if wish == Wish::Cancel {
                self.change(|connection| Queue::cancel_waiting(connection, job))?;
                self.queue.shared.automatic.ring();
            }
        }
        self.scan_job(job)
    }

    pub fn scan_job(&self, id: i64) -> Result<ScanJob> {
        let active = lock(self.active());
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
        let active = lock(self.active());
        let live = running(&active);
        let jobs = lock(&self.reader)
            .prepare_cached("SELECT * FROM scan_jobs WHERE id < ?1 ORDER BY id DESC LIMIT ?2")?
            .query_map((before, PAGE + 1), read_job)?
            .map(|job| job.map(|job| with_progress(job, live)))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Page::of(jobs, PAGE, |job| job.id))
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
        Ok(Page::of(errors, PAGE, |error| error.id))
    }

    // Search, settings and privacy

    pub fn search_files(&self, query: &SearchQuery) -> Result<Page<FileRow>> {
        search::search(&lock(&self.reader), query)
    }

    pub fn get_file(&self, id: i64) -> Result<FileDetails> {
        let mut details = search::details(&lock(&self.reader), id)?.ok_or_else(opening::gone)?;
        details.archive = self
            .documents()
            .is_some_and(|reader| reader.lists(&details.file.name));
        details.tables = self
            .documents()
            .is_some_and(|reader| reader.has_tables(&details.file.name));
        details.recording = self
            .documents()
            .is_some_and(|reader| reader.is_recording(&details.file.name));
        Ok(details)
    }

    /// Files with nearly this name, for a search that finds nothing.
    pub fn close_names(&self, query: &SearchQuery) -> Result<Vec<FileRow>> {
        search::close_names(&lock(&self.reader), query)
    }

    /// How many files a search finds.
    pub fn count_files(&self, query: &SearchQuery) -> Result<i64> {
        search::count(&lock(&self.reader), query)
    }

    /// How many files a search finds, and how much space they use.
    pub fn measure_files(&self, query: &SearchQuery) -> Result<(i64, i64)> {
        search::measure(&lock(&self.reader), query)
    }

    /// The day and the time on this computer: weekday from Sunday as 0, year, month, day, hour and minute.
    pub fn local_now(&self) -> Result<[i64; 6]> {
        search::local_now(&lock(&self.reader))
    }

    /// The first and the last millisecond of a time, for a [`SearchQuery`].
    pub fn between(&self, days: crate::types::Days) -> Result<(Option<i64>, Option<i64>)> {
        search::between(&lock(&self.reader), days)
    }

    pub fn list_saved_searches(&self) -> Result<Vec<SavedSearch>> {
        saved::list(&lock(&self.reader))
    }

    pub fn save_search(&self, name: &str, search: &SavedChoices) -> Result<i64> {
        self.change(|connection| saved::save(connection, name, search))
    }

    pub fn rename_saved_search(&self, id: i64, name: &str) -> Result<()> {
        self.change(|connection| saved::rename(connection, id, name))
    }

    pub fn delete_saved_search(&self, id: i64) -> Result<()> {
        self.change(|connection| saved::delete(connection, id))
    }

    pub fn list_groups(&self) -> Result<Vec<FileGroup>> {
        groups::list(&lock(&self.reader))
    }

    pub fn list_group_files(&self, group: i64, cursor: Option<&str>) -> Result<Page<GroupFile>> {
        groups::files(&lock(&self.reader), group, cursor)
    }

    pub fn add_group(&self, kind: GroupKind, name: &str) -> Result<i64> {
        self.change(|connection| groups::add(connection, kind, name))
    }

    pub fn rename_group(&self, id: i64, name: &str) -> Result<()> {
        self.change(|connection| groups::rename(connection, id, name))
    }

    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.change(|connection| groups::delete(connection, id))
    }

    /// Puts a file in exactly these groups and in tags with these names, which are made if needed. An
    /// empty note removes the note.
    pub fn set_file_groups(
        &self,
        file: i64,
        groups: &[i64],
        new_tags: &[String],
        note: &str,
    ) -> Result<()> {
        self.change(|connection| groups::set(connection, file, groups, new_tags, note))
    }

    pub fn set_bookmark(&self, file: i64, on: bool) -> Result<()> {
        self.change(|connection| groups::set_bookmark(connection, file, on))
    }

    pub fn take_out_of_group(&self, group: i64, file: i64) -> Result<()> {
        self.change(|connection| groups::take_out(connection, group, file))
    }

    /// Finds text inside documents, one result for each place.
    pub fn search_contents(&self, query: &SearchQuery) -> Result<Page<ContentHit>> {
        texts::search(&lock(&self.reader), query)
    }

    /// `None` when this version does not read documents, so that nothing about it is offered.
    pub fn text_summary(&self) -> Result<Option<TextSummary>> {
        let Some(reader) = &self.queue.shared.reader else {
            return Ok(None);
        };
        texts::summary(&lock(&self.reader), reader.reads_scans()).map(Some)
    }

    /// A document's text as it was stored. The file itself is not opened.
    pub fn read_text(
        &self,
        file: i64,
        text: &str,
        at: Option<i64>,
        backwards: bool,
    ) -> Result<TextPage> {
        texts::read(&lock(&self.reader), file, text, at, backwards)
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

    /// A connection of its own for reading, so that slow work does not hold up a search.
    pub(crate) fn own_reader(&self) -> Result<Connection> {
        let connection = db::connect(&self.queue.shared.path)?;
        connection.pragma_update(None, "query_only", true)?;
        Ok(connection)
    }

    /// One level of the space map.
    pub fn space_map(&self, level: SpaceLevel) -> Result<SpaceMap> {
        insights::space_map(&self.own_reader()?, level, 0)
    }

    /// The same level without its `skip` largest, which is what its box for the rest holds.
    pub fn space_map_from(&self, level: SpaceLevel, skip: usize) -> Result<SpaceMap> {
        insights::space_map(&self.own_reader()?, level, skip)
    }

    /// What may be worth a look. Nothing here changes a file.
    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        insights::suggestions(&self.own_reader()?)
    }

    pub fn list_suggestion(
        &self,
        kind: SuggestionKind,
        cursor: Option<&str>,
    ) -> Result<Page<SuggestionEntry>> {
        insights::entries(&self.own_reader()?, kind, start(cursor)? as usize)
    }

    pub fn storage_history(&self) -> Result<StorageHistory> {
        self.queue.shared.with_history(insights::history)
    }

    pub fn delete_storage_history(&self) -> Result<()> {
        self.queue.shared.with_history(insights::forget)
    }

    pub(crate) fn storage(&self) -> Result<storage::Totals> {
        storage::read(&lock(&self.reader))
    }

    /// When the files were last changed.
    pub fn file_dates(&self) -> Result<FileDates> {
        storage::dates(&self.own_reader()?)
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

    pub(crate) fn similar_documents(&self) -> Result<Vec<similar::Known>> {
        similar::load(&lock(&self.reader))
    }

    pub(crate) fn similar_page(
        &self,
        groups: Vec<similar::Group>,
        cursor: Option<&str>,
    ) -> Result<Page<SimilarGroup>> {
        similar::page(&lock(&self.reader), groups, cursor)
    }

    pub(crate) fn document(&self, file: i64) -> Result<compare::Document> {
        compare::load(&lock(&self.reader), file)
    }

    pub(crate) fn comparison(
        &self,
        files: [i64; 2],
        documents: &[compare::Document; 2],
        changes: compare::Changes,
    ) -> Result<Comparison> {
        compare::answer(&lock(&self.reader), files, documents, changes)
    }

    pub(crate) fn empty_candidates(&self, start: usize) -> Result<Vec<empty::Candidate>> {
        empty::candidates(&lock(&self.reader), start)
    }

    pub(crate) fn folder_place(&self, id: i64) -> Result<opening::FolderPlace> {
        opening::FolderPlace::load(&lock(&self.reader), id)
    }

    /// Every setting this version supports.
    pub fn get_settings(&self) -> Result<BTreeMap<&'static str, String>> {
        settings::all(&lock(&self.reader))
    }

    /// Refuses unknown keys and values. Scan settings apply to the next scan.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<BTreeMap<&'static str, String>> {
        self.change_settings(|connection| settings::set(connection, key, value))
    }

    /// Puts every setting back to its default. Folders, skip rules and the index stay.
    pub fn reset_settings(&self) -> Result<BTreeMap<&'static str, String>> {
        self.change_settings(settings::reset)
    }

    pub(crate) fn export_settings(&self, with_rules: bool) -> Result<String> {
        transfer::export(&lock(&self.reader), with_rules)
    }

    pub(crate) fn preview_import(&self, import: &Import, id: i64) -> Result<ImportPreview> {
        transfer::preview(&lock(&self.reader), import, id)
    }

    pub(crate) fn apply_import(
        &self,
        import: &Import,
        allow_weaker: bool,
    ) -> Result<BTreeMap<&'static str, String>> {
        self.change_settings(|connection| transfer::apply(connection, import, allow_weaker))
    }

    /// All of `action` happens or none of it, and then what already runs is told.
    fn change_settings(
        &self,
        action: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<BTreeMap<&'static str, String>> {
        let (redact, limits) = self.change(|connection| {
            // It reads before it writes. Taking the turn to write at once makes it wait for a running job,
            // instead of failing when that job writes in between.
            let transaction =
                Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
            let contents = |connection| settings::is_on(connection, settings::CONTENTS);
            let before = contents(&transaction)?;
            let meant = settings::is_on(&transaction, settings::MEANING)?;
            let languages = settings::scan_languages(&transaction)?;
            let memory = settings::memory_limit(&transaction)?;
            let frequency = settings::schedule(&transaction)?.frequency;
            action(&transaction)?;
            let schedule = settings::schedule(&transaction)?;
            if schedule.frequency != frequency {
                // The first scan comes at the next time, not at once.
                let time = self.queue.shared.automatic.time(&transaction)?;
                automatic::change_record(&transaction, |record| {
                    neofile_schedule::switched_on(&schedule, record, time);
                })?;
            }
            // Switched off means that nothing of it is kept.
            if !settings::is_on(&transaction, settings::REMEMBER_OPENED)? {
                recent::forget_opened(&transaction)?;
            }
            if !settings::is_on(&transaction, settings::REMEMBER_MOVED)? {
                recent::forget_trail(&transaction)?;
            }
            if before && !contents(&transaction)? {
                // Switched off means that no text is kept. A job that is reading notices this too.
                texts::forget_all(&transaction)?;
            }
            if meant && !settings::is_on(&transaction, settings::MEANING)? {
                meaning::forget_all(&transaction)?;
            }
            let wanted = settings::scan_languages(&transaction)?;
            // Switched off, the text that was found stays.
            if !wanted.is_empty() && wanted != languages {
                texts::read_scans_again(&transaction, self.queue.shared.reader.as_deref())?;
            }
            let most = |limit: Option<u64>| limit.unwrap_or(u64::MAX);
            if most(settings::memory_limit(&transaction)?) > most(memory) {
                texts::read_short_again(&transaction)?;
            }
            let now = (
                settings::is_on(&transaction, settings::REDACT_LOGS)?,
                settings::limits(&transaction)?,
            );
            transaction.commit()?;
            Ok(now)
        })?;
        self.log.set_redact(redact);
        self.queue.shared.pace.set(limits);
        // Skip rules and settings can both come in with a file.
        self.queue.shared.automatic.reload();
        self.prepare_meaning_if_needed_and_possible();
        self.get_settings()
    }

    /// After a change of settings. The change itself is done, so a problem here must not look like its failure:
    /// the next scan tries again.
    fn prepare_meaning_if_needed_and_possible(&self) {
        if let Err(error) = self.prepare_meaning_if_needed() {
            self.log.write(Event::Failed { code: error.code });
        }
    }

    /// Where to put the window, unless the person turned that off.
    pub fn window_place(&self) -> Result<Option<WindowPlace>> {
        settings::window_place(&lock(&self.reader))
    }

    pub fn set_window_place(&self, place: &WindowPlace) -> Result<()> {
        self.change(|connection| settings::set_window_place(connection, place))
    }

    pub fn privacy_status(&self) -> PrivacyStatus {
        let shared = &self.queue.shared;
        let size = |suffix: &str| {
            std::fs::metadata(shared.data.join(format!("index.db{suffix}")))
                .map_or(0, |metadata| metadata.len())
        };
        PrivacyStatus {
            index_path: platform::display_path(&shared.path),
            index_bytes: size("") + size("-wal") + size("-shm"),
            log_path: platform::display_path(self.log.path()),
            encrypted: false,
            network_features: Vec::new(),
        }
    }
}

/// Where a page of a list that has no lasting order starts.
fn start(cursor: Option<&str>) -> Result<i64> {
    Ok(parse_cursor(cursor)?.unwrap_or(0).max(0))
}

fn to_ms(ns: i64) -> i64 {
    ns.div_euclid(1_000_000)
}

fn read_job(row: &Row<'_>) -> rusqlite::Result<ScanJob> {
    let kind = JobKind::parse(&row.get::<_, String>("kind")?).unwrap_or(JobKind::Scan);
    Ok(ScanJob {
        id: row.get("id")?,
        kind,
        files_total: None,
        root_id: match kind {
            JobKind::Scan | JobKind::Moves => row.get("root_id")?,
            _ => 0,
        },
        state: match row.get::<_, String>("state")?.as_str() {
            "queued" => JobState::Queued,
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
        held: None,
        automatic: row.get::<_, String>("origin")? != "person",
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
            Wish::Run => {
                job.held = control.hold();
                job.held.map_or(JobState::Running, |_| JobState::Paused)
            }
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

pub(crate) fn parse_cursor(cursor: Option<&str>) -> Result<Option<i64>> {
    cursor
        .map(|cursor| {
            cursor
                .parse()
                .map_err(|_| Error::invalid("The next page could not be found."))
        })
        .transpose()
}
