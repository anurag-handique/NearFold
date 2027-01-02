//! Owns the data folder: opens the index, keeps a second copy of the app out, and resets.

use crate::archive::{self, Listing};
use crate::assist::{self, Place as NewPlace, ReadFile, TextOf};
use crate::automatic::{Clock, IdleTime};
use crate::compare;
use crate::empty;
use crate::error::{Error, ErrorCode, Result};
use crate::export::{self, Stop};
use crate::extract::Extraction;
use crate::file_rules;
use crate::index::{Index, parse_cursor};
use crate::insights;
use crate::knowledge::Knowledge;
use crate::log::{Event, Log};
use crate::meaning::{self, MeaningModel};
use crate::notices::Notify;
use crate::opening::Launcher;
use crate::organise::{self, Draft};
use crate::platform;
use crate::policy::SystemFolders;
use crate::rebuild;
use crate::scanner::{LookAround, lock};
use crate::similar;
use crate::texts::DocumentReader;
use crate::transfer::{self, Import};
use crate::types::{
    ArchivePage, Change, ChangeItem, CompareOptions, Comparison, ContentHit, EmptyFolder,
    ExportChoices, FileRow, FoundText, ImportPreview, LooseFolder, ModelRule, Page, Plan,
    RebuildResult, ReportFormat, RuleChoices, RulePlace, RulePreview, RuleSuggestions, ScanJob,
    SearchQuery, SimilarGroup, SortBy, StorageSummary, Within,
};
use neofile_watch::Timing as WatchTiming;
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};

/// What the app adds to the core.
#[derive(Clone, Default)]
pub struct Parts {
    /// Is told what is worth a notification.
    pub notify: Option<Notify>,
    /// Without it, nothing inside documents is read or offered.
    pub reader: Option<Arc<dyn DocumentReader>>,
    /// Without it, nothing about search by meaning is offered.
    pub meaning: Option<Arc<dyn MeaningModel>>,
    /// Without it, background work does not notice the battery, the clock or a full-screen app.
    pub look: Option<LookAround>,
    /// When given, no other folder can be added and no file outside it can move. For builds that try something
    /// new on made-up files.
    pub only: Option<PathBuf>,
    /// How many seconds nobody has used the PC. Without it, a scan that waits for that never starts.
    pub idle: Option<IdleTime>,
    /// Another clock for the schedule, and other waiting times for watched folders. For tests.
    pub clock: Option<Clock>,
    pub watch_timing: Option<WatchTiming>,
}

pub struct Engine {
    data: PathBuf,
    system: SystemFolders,
    parts: Parts,
    log: Arc<Log>,
    /// Held for as long as the app runs.
    _only_copy: File,
    index: RwLock<Result<Index>>,
    /// The number and contents of the last file with settings that was read, until it is used.
    import: Mutex<(i64, Option<Import>)>,
    /// The archive that was listed last.
    archive: Mutex<Option<Listing>>,
    /// The same for the last plan. Locked for as long as the journal is used from here.
    draft: Mutex<(i64, Option<Draft>)>,
    /// The same for the last preview of a file rule, and how to stop the one that runs.
    preview: Mutex<(i64, Option<neofile_rules::Preview>)>,
    stop_preview: Mutex<Option<Arc<AtomicBool>>>,
    /// How to stop the export that runs.
    export: Mutex<Option<Arc<Stop>>>,
    /// Held while the tables of a file are read, so that asking twice does not read it twice at once.
    pub(crate) tables: Mutex<()>,
    /// Held while a copy of the settings is written.
    pub(crate) backup: Mutex<()>,
    /// How many small pictures are being made.
    pub(crate) pictures: Turns,
    /// Names and dates found in documents.
    knowledge: Knowledge,
    /// Extracting from a ZIP file.
    extraction: Extraction,
}

/// Lets a few threads through at a time. The others wait.
#[derive(Default)]
pub(crate) struct Turns {
    taken: Mutex<usize>,
    free: Condvar,
}

pub(crate) struct Turn<'a>(&'a Turns);

const AT_ONCE: usize = 3;

impl Turns {
    fn take(&self) -> Turn<'_> {
        let mut taken = lock(&self.taken);
        while *taken >= AT_ONCE {
            taken = self
                .free
                .wait(taken)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *taken += 1;
        Turn(self)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.0.taken) -= 1;
        self.0.free.notify_one();
    }
}

impl Engine {
    /// Opens or creates the index in `data`. A damaged index is not an error here: every use of it
    /// reports the problem, and `reset_index` can replace it.
    pub fn open(data: &Path, system: SystemFolders) -> Result<Self> {
        Self::open_with(data, system, Parts::default())
    }

    pub fn open_with(data: &Path, system: SystemFolders, parts: Parts) -> Result<Self> {
        let logs = data.join("logs");
        platform::create_private_folder(&logs)?;
        // One true path, so that the index's own folder is recognised during a scan.
        let data = PathBuf::from(platform::display_path(&fs::canonicalize(data)?));
        let only_copy = File::create(data.join("index.lock"))?;
        only_copy.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                Error::new(ErrorCode::AlreadyRunning, "Neofile is already open.")
            }
            TryLockError::Error(error) => error.into(),
        })?;
        let log = Arc::new(Log::new(data.join("logs").join("neofile.log")));
        let index = open_index(&data, &system, &parts, &log);
        // The last time may have ended without closing, such as when the PC was switched off.
        if let Ok(index) = &index {
            let _ = index.clear_if_wanted();
        }
        Ok(Self {
            data,
            system,
            parts,
            log,
            _only_copy: only_copy,
            index: RwLock::new(index),
            import: Mutex::new((0, None)),
            archive: Mutex::new(None),
            draft: Mutex::new((0, None)),
            preview: Mutex::new((0, None)),
            stop_preview: Mutex::new(None),
            export: Mutex::new(None),
            tables: Mutex::new(()),
            backup: Mutex::new(()),
            pictures: Turns::default(),
            extraction: Extraction::default(),
            knowledge: Knowledge::default(),
        })
    }

    /// Stops the running job at a safe point and keeps the queue for the next start. The app calls this when
    /// it ends, because its process then goes away without dropping anything.
    pub fn close(&self) {
        // It uses the index until it ends.
        self.cancel_export();
        self.cancel_extract();
        self.knowledge.close();
        self.cancel_rule_preview();
        let _ = self.with(Index::clear_if_wanted);
        *self
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Err(Error::new(ErrorCode::Unavailable, "Neofile is closing."));
    }

    pub(crate) fn knowledge(&self) -> &Knowledge {
        &self.knowledge
    }

    pub(crate) fn extraction(&self) -> &Extraction {
        &self.extraction
    }

    pub(crate) fn system(&self) -> &SystemFolders {
        &self.system
    }

    pub(crate) fn only(&self) -> Option<&Path> {
        self.parts.only.as_deref()
    }

    /// Neofile's own folder.
    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    fn open_index(&self) -> Result<Index> {
        open_index(&self.data, &self.system, &self.parts, &self.log)
    }

    /// A small JPEG picture of a photo or of the first page of a PDF. None when the file has none.
    pub fn small_picture(&self, id: i64, side: u32) -> Result<Option<Vec<u8>>> {
        let (peek, reader, name) = self.with(|index| {
            let name = index.get_file(id)?.file.name;
            let reader = index
                .documents()
                .filter(|reader| reader.has_picture(&name))
                .map(Arc::clone);
            Ok((index.peek(id)?, reader, name))
        })?;
        let Some(reader) = reader else {
            return Ok(None);
        };
        // The index is free while the file is read, and only a few are read at once.
        let _turn = self.pictures.take();
        let Ok(file) = peek.open() else {
            return Ok(None);
        };
        Ok(reader.picture(&file, &name, side).unwrap_or(None))
    }

    /// Runs `action` with the index, or explains why there is none.
    pub fn with<T>(&self, action: impl FnOnce(&Index) -> Result<T>) -> Result<T> {
        let index = self
            .index
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let result = index.as_ref().map_err(Error::clone).and_then(|index| {
            if index.damaged().load(Ordering::Acquire) {
                return Err(Error::damaged());
            }
            let result = action(index);
            // Damage does not go away, so from now on every use says so.
            if matches!(&result, Err(error) if error.code == ErrorCode::IndexDamaged) {
                index.damaged().store(true, Ordering::Release);
            }
            result
        });
        if let Err(error) = &result
            && matches!(error.code, ErrorCode::Internal | ErrorCode::IndexDamaged)
        {
            self.log.write(Event::Failed { code: error.code });
        }
        result
    }

    /// Opens a file with its usual app. Refuses programs, scripts and anything that has changed place.
    pub fn open_file(&self, id: i64, launcher: &dyn Launcher) -> Result<()> {
        // The index is free again before the system is asked, because the system may take its time.
        self.with(|index| index.place_of(id))?.open(launcher)?;
        // The file is open, so a problem with remembering it must not look like one with opening. `with`
        // writes it to the log.
        let _ = self.with(|index| index.opened(id));
        Ok(())
    }

    /// Selects a file in the system's file manager. Works for every type.
    pub fn reveal_file(&self, id: i64, launcher: &dyn Launcher) -> Result<()> {
        self.with(|index| index.place_of(id))?.reveal(launcher)
    }

    /// Documents that are likely to be related, by the wording they have in common.
    pub fn list_similar(&self, cursor: Option<&str>) -> Result<Page<SimilarGroup>> {
        let documents = self.with(|index| index.similar_documents())?;
        // The index is free while they are compared.
        let groups = similar::group(&documents);
        self.with(|index| index.similar_page(groups, cursor))
    }

    /// The differences between the text of two documents, as it is in the index.
    pub fn compare_files(
        &self,
        left: i64,
        right: i64,
        options: CompareOptions,
    ) -> Result<Comparison> {
        let documents = [
            self.with(|index| index.document(left))?,
            self.with(|index| index.document(right))?,
        ];
        let changes = compare::compare(&documents[0], &documents[1], options);
        self.with(|index| index.comparison([left, right], &documents, changes))
    }

    /// Folders that are empty on the disk now, of those the last scan found nothing in.
    pub fn list_empty_folders(&self, cursor: Option<&str>) -> Result<Page<EmptyFolder>> {
        let start = empty::read_cursor(cursor)?;
        // The index is free while the disk is read.
        let candidates = self.with(|index| index.empty_candidates(start))?;
        Ok(empty::check(candidates, start))
    }

    pub fn reveal_folder(&self, id: i64, launcher: &dyn Launcher) -> Result<()> {
        self.with(|index| index.folder_place(id))?.reveal(launcher)
    }

    /// The type a file's contents show, when its name says otherwise. Reads the first few KiB, once for
    /// each version of the file.
    pub fn unexpected_type(&self, id: i64) -> Result<Option<String>> {
        let peek = self.with(|index| index.peek(id))?;
        if let Some(known) = peek.known() {
            return Ok(peek.surprise(Some(known)));
        }
        // The index is free while the disk is read.
        let Some(found) = peek.look() else {
            return Ok(None);
        };
        self.with(|index| index.store_type(&peek, id, found))?;
        Ok(peek.surprise(Some(found)))
    }

    /// What one folder inside an archive holds. Reads the archive's own list and unpacks nothing.
    pub fn list_archive(&self, id: i64, folder: &str, cursor: Option<&str>) -> Result<ArchivePage> {
        // Taken first, so that asking twice at once reads the archive only once.
        let mut last = lock(&self.archive);
        let (peek, reader, name) = self.with(|index| {
            let name = index.get_file(id)?.file.name;
            let reader = index
                .documents()
                .filter(|reader| reader.lists(&name))
                .ok_or_else(|| Error::invalid("What is inside this file cannot be listed."))?;
            Ok((index.peek(id)?, Arc::clone(reader), name))
        })?;
        // The index is free while the archive is read.
        archive::list(&mut last, &*reader, &peek, (id, &name), folder, cursor)
    }

    /// Places in documents that are close in meaning to what was typed, the closest first.
    pub fn search_meaning(&self, query: &SearchQuery) -> Result<Page<ContentHit>> {
        let model = self.with(|index| index.meaning())?;
        // The index is free while the model works.
        let go = AtomicBool::new(false);
        match meaning::vector_for(&*model, &query.text, &go)? {
            Some(vector) => self.with(|index| index.search_meaning(&*model, &vector, query)),
            None => Ok(Page {
                items: Vec::new(),
                next_cursor: None,
            }),
        }
    }

    /// Text that may answer a question, by words and, if that is ready, by meaning. `expression` is in
    /// SQLite's search language and must be made by the app, never by the person or a model.
    pub fn text_for_question(
        &self,
        question: &str,
        expression: Option<&str>,
        within: &Within,
        limit: usize,
        cancel: &AtomicBool,
    ) -> Result<Vec<FoundText>> {
        let model = self.with(|index| index.meaning_if_ready())?;
        let vector = match &model {
            // Without it, the words still find something.
            Some(model) => meaning::vector_for(&**model, question, cancel).unwrap_or_default(),
            None => None,
        };
        let by_meaning = model.as_deref().zip(vector.as_deref());
        self.with(|index| index.text_for_question(expression, by_meaning, within, limit))
    }

    /// Saves the settings in a file. The path comes from the system's dialog, never from the interface.
    pub fn export_settings(&self, path: &Path, with_rules: bool) -> Result<()> {
        let text = self.with(|index| index.export_settings(with_rules))?;
        transfer::save(path, &text, &self.data)
    }

    /// Writes what Neofile holds to a ZIP file. The path comes from the system's dialog, never from the
    /// interface. Returns false when it was cancelled, and then leaves nothing behind.
    pub fn export_data(&self, path: &Path, choices: ExportChoices) -> Result<bool> {
        self.with(|index| {
            let reader = index.own_reader()?;
            let stop = Arc::new(Stop::new(&reader));
            {
                let mut running = lock(&self.export);
                if running.is_some() {
                    return Err(Error::new(
                        ErrorCode::AlreadyRunning,
                        "Another export is still being written.",
                    ));
                }
                *running = Some(Arc::clone(&stop));
            }
            let result = export::data(&reader, &stop, choices, path, &self.data);
            *lock(&self.export) = None;
            result
        })
    }

    /// Does nothing when no export runs.
    pub fn cancel_export(&self) {
        if let Some(stop) = &*lock(&self.export) {
            stop.ask();
        }
    }

    /// Writes a report on a tag or a collection. The path comes from the system's dialog. Returns how many
    /// letters a PDF cannot show.
    pub fn export_report(
        &self,
        path: &Path,
        group: i64,
        files: bool,
        notes: bool,
        format: ReportFormat,
    ) -> Result<usize> {
        self.with(|index| {
            let reader = index.own_reader()?;
            export::report(&reader, group, files, notes, format, path, &self.data)
        })
    }

    /// Reads a file with settings and says what it would change. Changes nothing.
    pub fn read_import(&self, path: &Path) -> Result<ImportPreview> {
        self.keep_import(transfer::read(path)?)
    }

    pub(crate) fn keep_import(&self, import: Import) -> Result<ImportPreview> {
        let mut last = lock(&self.import);
        let id = last.0 + 1;
        let preview = self.with(|index| index.preview_import(&import, id))?;
        *last = (id, Some(import));
        Ok(preview)
    }

    /// Takes over what `read_import` showed. Changes that protect less need `allow_weaker`.
    pub fn apply_import(
        &self,
        id: i64,
        allow_weaker: bool,
    ) -> Result<BTreeMap<&'static str, String>> {
        let mut last = lock(&self.import);
        let import = last
            .1
            .as_ref()
            .filter(|_| last.0 == id)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "Choose the file again."))?;
        let settings = self.with(|index| index.apply_import(import, allow_weaker))?;
        last.1 = None;
        Ok(settings)
    }

    /// Folders that can be organised.
    pub fn loose_folders(&self) -> Result<Vec<LooseFolder>> {
        self.with(|index| index.loose_folders())
    }

    /// The plan for places that an AI model suggested and the person looked at. Changes nothing.
    pub fn plan_places(&self, folder: i64, places: &[NewPlace]) -> Result<Plan> {
        let mut last = lock(&self.draft);
        let draft =
            self.with(|index| assist::plan(&index.own_reader()?, last.0 + 1, folder, places))?;
        let shown = draft.shown.clone();
        *last = (shown.id, Some(draft));
        Ok(shown)
    }

    /// The plan for new names, from the person or from a model. Changes nothing.
    pub fn plan_names(&self, names: Vec<(i64, String)>) -> Result<Plan> {
        let files: Vec<i64> = names.iter().map(|(file, _)| *file).collect();
        let top = self.with(|index| assist::top_of(&index.own_reader()?, &files))?;
        let places: Vec<_> = names
            .into_iter()
            .map(|(file, name)| NewPlace {
                file,
                folder: None,
                name: Some(name),
            })
            .collect();
        self.plan_places(top, &places)
    }

    /// The plan for moving files into one folder that is there. Changes nothing.
    pub fn plan_into(&self, files: &[i64], folder: i64) -> Result<Plan> {
        let (top, places) =
            self.with(|index| assist::into_folder(&index.own_reader()?, files, folder))?;
        self.plan_places(top, &places)
    }

    /// The plan for what the person asked for in their own words: files into a folder that is there. It is true if
    /// something else may need one of the files where it is. Changes nothing.
    pub fn plan_asked_into(&self, files: &[i64], folder: i64) -> Result<(Plan, bool)> {
        let (top, places) =
            self.with(|index| assist::into_folder(&index.own_reader()?, files, folder))?;
        self.plan_asked(top, &places)
    }

    /// The same for a folder that approval would make, beside the files.
    pub fn plan_asked_into_new(&self, files: &[i64], name: &str) -> Result<(Plan, bool)> {
        let (top, places) =
            self.with(|index| assist::into_new_folder(&index.own_reader()?, files, name))?;
        self.plan_asked(top, &places)
    }

    /// The same for a new name.
    pub fn plan_asked_name(&self, file: i64, name: String) -> Result<(Plan, bool)> {
        let top = self.with(|index| assist::top_of(&index.own_reader()?, &[file]))?;
        let place = NewPlace {
            file,
            folder: None,
            name: Some(name),
        };
        self.plan_asked(top, &[place])
    }

    fn plan_asked(&self, folder: i64, places: &[NewPlace]) -> Result<(Plan, bool)> {
        let mut last = lock(&self.draft);
        let (draft, needed) = self
            .with(|index| assist::plan_asked(&index.own_reader()?, last.0 + 1, folder, places))?;
        let shown = draft.shown.clone();
        *last = (shown.id, Some(draft));
        Ok((shown, needed))
    }

    /// Files with exactly this name, with or without their type.
    pub fn files_called(&self, name: &str, root: Option<i64>, most: usize) -> Result<Vec<FileRow>> {
        self.with(|index| assist::files_called(&index.own_reader()?, name, root, most))
    }

    /// Folders with exactly this name.
    pub fn folders_called(&self, name: &str, most: usize) -> Result<Vec<i64>> {
        self.with(|index| assist::folders_called(&index.own_reader()?, name, most))
    }

    /// Folders with one of these words in their name, for a request in the person's own words.
    pub fn folders_named(&self, words: &[String], most: usize) -> Result<Vec<(i64, String)>> {
        self.with(|index| assist::folders_named(&index.own_reader()?, words, most))
    }

    /// Folders that a model may name in a rule.
    pub fn folders_for_rule(&self) -> Result<Vec<RulePlace>> {
        self.with(|index| file_rules::places(&index.own_reader()?))
    }

    /// Reads a rule that a model wrote, to show it in the form. Nothing is kept. `None` if it is no rule.
    pub fn read_model_rule(&self, request: &str, answer: &str) -> Result<Option<ModelRule>> {
        self.with(|index| file_rules::from_model(&index.own_reader()?, request, answer))
    }

    /// A file and up to `most` bytes of its text. The text never goes to the interface as it is.
    pub fn read_for_suggestion(&self, file: i64, most: usize) -> Result<ReadFile> {
        self.with(|index| assist::read_file(&index.own_reader()?, file, most))
    }

    /// The files directly in a folder, the names of the folders in it, and whether there are more files.
    pub fn read_loose_files(
        &self,
        folder: i64,
        most: usize,
    ) -> Result<(Vec<ReadFile>, Vec<String>, bool)> {
        self.with(|index| assist::loose_files(&index.own_reader()?, folder, most))
    }

    /// Text for a summary, and whether there is more than this.
    pub fn read_for_summary(&self, of: &TextOf) -> Result<(Vec<FoundText>, bool)> {
        self.with(|index| assist::passages(&index.own_reader()?, of))
    }

    /// The path of a folder as it is shown.
    pub fn folder_name(&self, folder: i64) -> Result<String> {
        self.with(|index| assist::folder_name(&index.own_reader()?, folder))
    }

    /// Says what would move where. Changes nothing.
    pub fn plan_moves(&self, folder: i64, by: SortBy) -> Result<Plan> {
        let mut last = lock(&self.draft);
        let draft = self.with(|index| index.plan(last.0 + 1, folder, by))?;
        let shown = draft.shown.clone();
        *last = (shown.id, Some(draft));
        Ok(shown)
    }

    /// Moves the files with these numbers, and no others. Each plan can be used once.
    pub fn approve_moves(&self, plan: i64, numbers: &[i64]) -> Result<ScanJob> {
        let mut last = lock(&self.draft);
        let draft = last
            .1
            .as_ref()
            .filter(|_| last.0 == plan)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "Make the plan again."))?;
        self.no_moves()?;
        let (_, root) = organise::approve(&self.data, draft, numbers)?;
        last.1 = None;
        self.start_moves(&root)
    }

    /// Moves the files of an earlier change back to where they were.
    pub fn undo_change(&self, change: i64) -> Result<ScanJob> {
        let _only = lock(&self.draft);
        self.no_moves()?;
        let root = organise::ask_undo(&self.data, change)?;
        self.start_moves(&root)
    }

    pub fn list_changes(&self, cursor: Option<&str>) -> Result<Page<Change>> {
        let before = parse_cursor(cursor)?.unwrap_or(i64::MAX);
        let _only = lock(&self.draft);
        self.settle_changes()?;
        organise::list(&self.data, before)
    }

    pub fn list_change_items(&self, change: i64, cursor: Option<&str>) -> Result<Page<ChangeItem>> {
        let after = parse_cursor(cursor)?.unwrap_or(0);
        organise::list_items(&self.data, change, after)
    }

    /// Says what a rule would do with the files that are there now. Changes nothing.
    pub fn preview_rule(&self, choices: &RuleChoices) -> Result<RulePreview> {
        let stop = Arc::new(AtomicBool::new(false));
        // A new preview takes the place of one that still runs.
        if let Some(older) = lock(&self.stop_preview).replace(Arc::clone(&stop)) {
            older.store(true, Ordering::Relaxed);
        }
        let mut last = lock(&self.preview);
        let id = last.0 + 1;
        let (shown, preview) = self.with(|index| {
            // The index is free for others while it looks through a large folder.
            file_rules::preview(&index.own_reader()?, id, choices, &stop)
        })?;
        *last = (id, Some(preview));
        Ok(shown)
    }

    pub fn cancel_rule_preview(&self) {
        if let Some(stop) = &*lock(&self.stop_preview) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Switches a rule on after the preview with this number, which must be of exactly this rule.
    pub fn turn_rule_on(&self, id: i64, preview: i64) -> Result<()> {
        let last = lock(&self.preview);
        let preview = last
            .1
            .as_ref()
            .filter(|_| last.0 == preview)
            .ok_or_else(|| Error::new(ErrorCode::NotFound, "Preview the rule again."))?;
        self.with(|index| index.turn_rule_on(id, preview))
    }

    /// What the rules that are on suggest for new files in an approved folder. Its plan is approved with
    /// `approve_moves`. Changes nothing.
    pub fn rule_suggestions(&self, root: i64) -> Result<RuleSuggestions> {
        let mut last = lock(&self.draft);
        self.settle_changes()?;
        let go = AtomicBool::new(false);
        let (shown, draft) = self.with(|index| {
            file_rules::suggest(&index.own_reader()?, &self.data, last.0 + 1, root, &go)
        })?;
        *last = (shown.plan.id, Some(draft));
        Ok(shown)
    }

    fn start_moves(&self, root: &str) -> Result<ScanJob> {
        let started = self.with(|index| index.start_moves(root));
        if started.is_err() {
            // Nothing will do it, so it must not wait for a later job.
            organise::settle(&self.data)?;
        }
        started
    }

    fn no_moves(&self) -> Result<()> {
        if self.settle_changes()? {
            return Ok(());
        }
        Err(Error::new(
            ErrorCode::AlreadyRunning,
            "Neofile is already moving files. Wait until that has finished.",
        ))
    }

    /// After a stop, finds out how far a move got. Returns false while one is still under way.
    fn settle_changes(&self) -> Result<bool> {
        if self.with(|index| index.is_moving())? {
            return Ok(false);
        }
        organise::settle(&self.data)?;
        Ok(true)
    }

    pub fn storage_summary(&self) -> Result<StorageSummary> {
        Ok(self.with(|index| index.storage())?.with_drives())
    }

    /// Replaces a damaged index with an empty one that keeps the folders, skip rules and settings that
    /// can be read. The folders must be scanned again. No file outside the data folder is touched.
    pub fn rebuild_index(&self, confirmed: bool) -> Result<RebuildResult> {
        if !confirmed {
            return Err(Error::invalid("Rebuilding the index must be confirmed."));
        }
        self.cancel_export();
        self.cancel_rule_preview();
        let mut index = self
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let damaged = match index.as_ref() {
            Ok(index) => index.damaged().load(Ordering::Acquire),
            Err(error) => error.code == ErrorCode::IndexDamaged,
        };
        if !damaged {
            return Err(Error::invalid("The index is not damaged."));
        }
        // Dropping it stops a running job and closes every connection.
        *index = Err(Error::new(
            ErrorCode::Unavailable,
            "The index is being rebuilt.",
        ));
        let result = rebuild::rebuild(&self.data);
        if result.is_ok() {
            self.log.write(Event::IndexRebuilt);
        }
        *index = self.open_index();
        let result = result?;
        index.as_ref().map_err(Error::clone)?;
        Ok(result)
    }

    /// Deletes the index and starts an empty one. Removes only Neofile's own index files; the
    /// folders that were scanned are not touched.
    pub fn reset_index(&self, confirmed: bool) -> Result<()> {
        if !confirmed {
            return Err(Error::invalid("Deleting the index must be confirmed."));
        }
        self.cancel_export();
        self.cancel_rule_preview();
        let mut index = self
            .index
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = index.as_ref()
            && error.code == ErrorCode::IndexTooNew
        {
            return Err(error.clone());
        }
        // Dropping it stops a running scan and closes every connection.
        *index = Err(Error::new(
            ErrorCode::Unavailable,
            "The index is being deleted.",
        ));
        let removed = rebuild::remove(&self.data, rebuild::FILES)
            .and_then(|()| rebuild::remove(&self.data, organise::FILES))
            .and_then(|()| rebuild::remove(&self.data, insights::FILES));
        if removed.is_ok() {
            self.log.write(Event::IndexDeleted);
        }
        *index = self.open_index();
        removed.map_err(|_| {
            Error::new(
                ErrorCode::Unavailable,
                "The index could not be deleted because another program is using it.",
            )
        })?;
        index.as_ref().map(|_| ()).map_err(Error::clone)
    }
}

fn open_index(data: &Path, system: &SystemFolders, parts: &Parts, log: &Arc<Log>) -> Result<Index> {
    let index = Index::open(data, system.clone(), parts.clone(), Arc::clone(log));
    if let Err(error) = &index {
        log.write(Event::Failed { code: error.code });
    }
    index
}
