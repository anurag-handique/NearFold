//! Everything the interface can ask for. Commands take IDs and plain values, never a file path; the
//! core checks each one again. Listed in docs/CONTRACTS.md.

pub mod about;
pub mod automatic;
pub mod documents;
pub mod profile;
pub mod vault;
pub mod voice;

use crate::ai::{Ai, AiStatus, ChosenModel, QuestionView, Scope, Task, WorkView};
use crate::hardware::ThisPc;
use crate::system;
use crate::talks::{Talk, Talks};
use crate::vault::Vaults;
use crate::voice::Voice;
use neofile_core::{
    AddedRoots, ArchivePage, Change, ChangeItem, CompareOptions, Comparison, ContentHit, CopyRow,
    DuplicateGroup, DuplicateSummary, EmptyFolder, Engine, Error, Exclusion, ExclusionKind,
    ExportChoices, FileDates, FileDetails, FileGroup, FileRow, GroupFile, GroupKind, ImportPreview,
    LooseFolder, MeaningSummary, Page, Plan, PrivacyStatus, RebuildResult, ReportFormat, Result,
    Root, SavedChoices, SavedSearch, ScanError, ScanJob, SearchQuery, SettingsBackup, SimilarGroup,
    SortBy, SpaceLevel, SpaceMap, StorageHistory, StorageSummary, Suggestion, SuggestionEntry,
    SuggestionKind, SystemLauncher, TextPage, TextSummary,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, WebviewWindow, command};
use tauri_plugin_dialog::{DialogExt, FilePath};

/// The index, or the reason the app has none, such as a second copy already being open.
pub struct App(pub Result<Engine>);

impl App {
    pub fn engine(&self) -> Result<&Engine> {
        self.0.as_ref().map_err(Error::clone)
    }
}

// `async` keeps this work off the window's own thread, so the window never freezes.

/// Opens the system's folder picker here, so the interface never handles a path it could change.
/// Several folders can be selected in it.
#[command(async)]
pub fn add_roots(app: State<'_, App>, window: WebviewWindow) -> Result<Option<AddedRoots>> {
    let engine = app.engine()?;
    if let Some(only) = crate::trial_folder(crate::MADE_UP_FILES) {
        return engine.with(|index| index.add_roots(&[only])).map(Some);
    }
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose folders to search")
        .blocking_pick_folders();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let paths = picked
        .into_iter()
        .map(on_this_pc)
        .collect::<Result<Vec<_>>>()?;
    engine.with(|index| index.add_roots(&paths)).map(Some)
}

fn on_this_pc(picked: FilePath) -> Result<PathBuf> {
    picked.into_path().map_err(|_| {
        Error::new(
            neofile_core::ErrorCode::InvalidInput,
            "That place is not on this PC.",
        )
    })
}

#[command(async)]
pub fn list_roots(app: State<'_, App>) -> Result<Vec<Root>> {
    app.engine()?.with(|index| index.list_roots())
}

#[command(async)]
pub fn remove_root(app: State<'_, App>, root_id: i64) -> Result<()> {
    app.engine()?.with(|index| index.remove_root(root_id))
}

#[command(async)]
pub fn start_scan(app: State<'_, App>, root_id: i64) -> Result<ScanJob> {
    app.engine()?.with(|index| index.start_scan(root_id))
}

#[command(async)]
pub fn pause_scan(app: State<'_, App>, job_id: i64) -> Result<ScanJob> {
    app.engine()?.with(|index| index.pause_scan(job_id))
}

#[command(async)]
pub fn resume_scan(app: State<'_, App>, job_id: i64) -> Result<ScanJob> {
    app.engine()?.with(|index| index.resume_scan(job_id))
}

#[command(async)]
pub fn cancel_scan(app: State<'_, App>, job_id: i64) -> Result<ScanJob> {
    app.engine()?.with(|index| index.cancel_scan(job_id))
}

#[command(async)]
pub fn list_scan_jobs(app: State<'_, App>, cursor: Option<String>) -> Result<Page<ScanJob>> {
    app.engine()?
        .with(|index| index.list_scan_jobs(cursor.as_deref()))
}

#[command(async)]
pub fn list_scan_errors(
    app: State<'_, App>,
    job_id: i64,
    cursor: Option<String>,
) -> Result<Page<ScanError>> {
    app.engine()?
        .with(|index| index.list_scan_errors(job_id, cursor.as_deref()))
}

#[command(async)]
pub fn search_files(app: State<'_, App>, query: SearchQuery) -> Result<Page<FileRow>> {
    app.engine()?.with(|index| index.search_files(&query))
}

#[command(async)]
pub fn search_contents(app: State<'_, App>, query: SearchQuery) -> Result<Page<ContentHit>> {
    app.engine()?.with(|index| index.search_contents(&query))
}

/// Files with nearly this name, for a search that found nothing.
#[command(async)]
pub fn close_names(app: State<'_, App>, query: SearchQuery) -> Result<Vec<FileRow>> {
    app.engine()?.with(|index| index.close_names(&query))
}

#[command(async)]
pub fn count_files(app: State<'_, App>, query: SearchQuery) -> Result<i64> {
    app.engine()?.with(|index| index.count_files(&query))
}

#[command(async)]
pub fn list_saved_searches(app: State<'_, App>) -> Result<Vec<SavedSearch>> {
    app.engine()?.with(|index| index.list_saved_searches())
}

#[command(async)]
pub fn save_search(app: State<'_, App>, name: String, search: SavedChoices) -> Result<i64> {
    app.engine()?
        .with(|index| index.save_search(&name, &search))
}

#[command(async)]
pub fn rename_saved_search(app: State<'_, App>, search_id: i64, name: String) -> Result<()> {
    app.engine()?
        .with(|index| index.rename_saved_search(search_id, &name))
}

#[command(async)]
pub fn delete_saved_search(app: State<'_, App>, search_id: i64) -> Result<()> {
    app.engine()?
        .with(|index| index.delete_saved_search(search_id))
}

#[command(async)]
pub fn list_groups(app: State<'_, App>) -> Result<Vec<FileGroup>> {
    app.engine()?.with(|index| index.list_groups())
}

#[command(async)]
pub fn list_group_files(
    app: State<'_, App>,
    group_id: i64,
    cursor: Option<String>,
) -> Result<Page<GroupFile>> {
    app.engine()?
        .with(|index| index.list_group_files(group_id, cursor.as_deref()))
}

#[command(async)]
pub fn add_group(app: State<'_, App>, kind: GroupKind, name: String) -> Result<i64> {
    app.engine()?.with(|index| index.add_group(kind, &name))
}

#[command(async)]
pub fn rename_group(app: State<'_, App>, group_id: i64, name: String) -> Result<()> {
    app.engine()?
        .with(|index| index.rename_group(group_id, &name))
}

#[command(async)]
pub fn delete_group(app: State<'_, App>, group_id: i64) -> Result<()> {
    app.engine()?.with(|index| index.delete_group(group_id))
}

#[command(async)]
pub fn set_file_groups(
    app: State<'_, App>,
    file_id: i64,
    group_ids: Vec<i64>,
    new_tags: Vec<String>,
    note: String,
) -> Result<()> {
    app.engine()?
        .with(|index| index.set_file_groups(file_id, &group_ids, &new_tags, &note))
}

#[command(async)]
pub fn set_bookmark(app: State<'_, App>, file_id: i64, on: bool) -> Result<()> {
    app.engine()?.with(|index| index.set_bookmark(file_id, on))
}

#[command(async)]
pub fn take_out_of_group(app: State<'_, App>, group_id: i64, file_id: i64) -> Result<()> {
    app.engine()?
        .with(|index| index.take_out_of_group(group_id, file_id))
}

#[command(async)]
pub fn get_text_summary(app: State<'_, App>) -> Result<Option<TextSummary>> {
    app.engine()?.with(|index| index.text_summary())
}

#[command(async)]
pub fn read_text(
    app: State<'_, App>,
    file_id: i64,
    text: String,
    at: Option<i64>,
    backwards: bool,
) -> Result<TextPage> {
    app.engine()?
        .with(|index| index.read_text(file_id, &text, at, backwards))
}

/// `folder` is a place inside the archive, only used to choose what to show.
#[command(async)]
pub fn list_archive(
    app: State<'_, App>,
    file_id: i64,
    folder: String,
    cursor: Option<String>,
) -> Result<ArchivePage> {
    app.engine()?
        .list_archive(file_id, &folder, cursor.as_deref())
}

#[command(async)]
pub fn read_documents(app: State<'_, App>) -> Result<ScanJob> {
    app.engine()?.with(|index| index.read_documents())
}

#[command(async)]
pub fn list_exclusions(app: State<'_, App>) -> Result<Vec<Exclusion>> {
    app.engine()?.with(|index| index.list_exclusions())
}

#[command(async)]
pub fn add_exclusion(
    app: State<'_, App>,
    root_id: Option<i64>,
    kind: ExclusionKind,
    pattern: String,
) -> Result<Exclusion> {
    app.engine()?
        .with(|index| index.add_exclusion(root_id, kind, &pattern))
}

#[command(async)]
pub fn remove_exclusion(app: State<'_, App>, exclusion_id: i64) -> Result<()> {
    app.engine()?
        .with(|index| index.remove_exclusion(exclusion_id))
}

#[command(async)]
pub fn get_file(app: State<'_, App>, file_id: i64) -> Result<FileDetails> {
    app.engine()?.with(|index| index.get_file(file_id))
}

#[command(async)]
pub fn open_file(app: State<'_, App>, file_id: i64) -> Result<()> {
    app.engine()?.open_file(file_id, &SystemLauncher)
}

#[command(async)]
pub fn reveal_file(app: State<'_, App>, file_id: i64) -> Result<()> {
    app.engine()?.reveal_file(file_id, &SystemLauncher)
}

/// Whether this system has a share panel.
#[command(async)]
pub fn can_share() -> bool {
    crate::share::is_possible()
}

/// Opens the share panel of the system for a text that is on the screen. The person chooses there where it goes.
#[command(async)]
pub fn share_text(window: tauri::WebviewWindow, app: State<'_, App>, text: String) -> Result<()> {
    app.engine()?;
    crate::share::text(&window, text)
}

#[command(async)]
pub fn list_similar(app: State<'_, App>, cursor: Option<String>) -> Result<Page<SimilarGroup>> {
    app.engine()?.list_similar(cursor.as_deref())
}

#[command(async)]
pub fn compare_files(
    app: State<'_, App>,
    file_id: i64,
    other_id: i64,
    options: Option<CompareOptions>,
) -> Result<Comparison> {
    app.engine()?
        .compare_files(file_id, other_id, options.unwrap_or_default())
}

#[command(async)]
pub fn list_empty_folders(
    app: State<'_, App>,
    cursor: Option<String>,
) -> Result<Page<EmptyFolder>> {
    app.engine()?.list_empty_folders(cursor.as_deref())
}

#[command(async)]
pub fn reveal_folder(app: State<'_, App>, folder_id: i64) -> Result<()> {
    app.engine()?.reveal_folder(folder_id, &SystemLauncher)
}

type Settings = BTreeMap<&'static str, String>;

#[command(async)]
pub fn get_settings(app: State<'_, App>) -> Result<Settings> {
    app.engine()?.with(|index| index.get_settings())
}

/// Everything outside the index that a setting changes. At the start of the app, and after each change.
pub fn follow(app: &AppHandle, settings: &Settings) {
    app.state::<Arc<Ai>>().follow(settings);
    app.state::<Arc<Voice>>().follow(settings);
    app.state::<Talks>().follow(settings);
    app.state::<Arc<Vaults>>().obey(settings);
    system::follow(app, settings);
}

/// Looks now and then whether a copy of the settings is due, also when the app stays open for days.
pub fn back_up_by_itself(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            // Not while the app is starting.
            std::thread::sleep(std::time::Duration::from_secs(60));
            if let Ok(engine) = app.state::<App>().engine() {
                let _ = engine.back_up_settings_if_due();
            }
            std::thread::sleep(std::time::Duration::from_secs(60 * 60));
        }
    });
}

/// Questions and answers of earlier days, if the person keeps them.
#[command(async)]
pub fn get_talks(app: State<'_, App>, talks: State<'_, Talks>) -> Result<Vec<Talk>> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    Ok(talks.get(&settings))
}

#[command(async)]
pub fn save_talks(app: State<'_, App>, kept: State<'_, Talks>, talks: Vec<Talk>) -> Result<()> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    kept.save(&settings, talks)
}

#[command(async)]
pub fn set_setting(
    app: State<'_, App>,
    handle: AppHandle,
    key: String,
    value: String,
) -> Result<Settings> {
    let engine = app.engine()?;
    if !neofile_core::is_setting(&key, &value) {
        return Err(Error::new(
            neofile_core::ErrorCode::InvalidInput,
            "That is not a choice for this setting.",
        ));
    }
    // What the PC cannot do is refused before it is stored.
    system::prepare(&handle, &key, &value)?;
    let settings = engine.with(|index| index.set_setting(&key, &value))?;
    follow(&handle, &settings);
    Ok(settings)
}

/// A small picture of a photo or of the first page of a PDF, as JPEG. Empty when there is none.
#[command(async)]
pub fn get_small_picture(
    app: State<'_, App>,
    file_id: i64,
    side: u32,
) -> Result<tauri::ipc::Response> {
    let picture = app.engine()?.small_picture(file_id, side)?;
    Ok(tauri::ipc::Response::new(picture.unwrap_or_default()))
}

#[command(async)]
pub fn list_settings_backups(app: State<'_, App>) -> Result<Vec<SettingsBackup>> {
    Ok(app.engine()?.list_settings_backups())
}

/// Returns false when nothing has changed since the last copy.
#[command(async)]
pub fn back_up_settings(app: State<'_, App>) -> Result<bool> {
    app.engine()?.back_up_settings()
}

/// Says what going back to this copy would change. `apply_import` does it.
#[command(async)]
pub fn read_settings_backup(app: State<'_, App>, at_ms: i64) -> Result<ImportPreview> {
    app.engine()?.read_settings_backup(at_ms)
}

#[command(async)]
pub fn get_settings_text(app: State<'_, App>) -> Result<String> {
    app.engine()?.settings_text()
}

/// Says what the text would change. `apply_import` does it.
#[command(async)]
pub fn read_settings_text(app: State<'_, App>, text: String) -> Result<ImportPreview> {
    app.engine()?.read_settings_text(&text)
}

/// The system's dialog asks before a file is replaced. Returns false when the person cancelled.
#[command(async)]
pub fn export_settings(
    app: State<'_, App>,
    window: WebviewWindow,
    with_rules: bool,
) -> Result<bool> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Save settings")
        .set_file_name(format!("{} settings.json", neofile_core::PRODUCT_NAME))
        .add_filter("Settings", &["json"])
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(false);
    };
    engine.export_settings(&on_this_pc(picked)?, with_rules)?;
    Ok(true)
}

/// Lets the person choose a file with settings and says what it would change. Changes nothing.
#[command(async)]
pub fn choose_import(app: State<'_, App>, window: WebviewWindow) -> Result<Option<ImportPreview>> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a file with settings")
        .add_filter("Settings", &["json"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    engine.read_import(&on_this_pc(picked)?).map(Some)
}

#[command(async)]
pub fn apply_import(
    app: State<'_, App>,
    handle: AppHandle,
    import_id: i64,
    allow_weaker: bool,
) -> Result<Settings> {
    let settings = app.engine()?.apply_import(import_id, allow_weaker)?;
    follow(&handle, &settings);
    Ok(settings)
}

#[command(async)]
pub fn reset_settings(app: State<'_, App>, handle: AppHandle, confirm: bool) -> Result<Settings> {
    if !confirm {
        return Err(Error::new(
            neofile_core::ErrorCode::InvalidInput,
            "Resetting the settings must be confirmed.",
        ));
    }
    let settings = app.engine()?.with(|index| index.reset_settings())?;
    follow(&handle, &settings);
    Ok(settings)
}

#[command(async)]
pub fn get_privacy_status(app: State<'_, App>) -> Result<PrivacyStatus> {
    app.engine()?.with(|index| Ok(index.privacy_status()))
}

#[command(async)]
pub fn reset_index(
    app: State<'_, App>,
    ai: State<'_, Arc<Ai>>,
    talks: State<'_, Talks>,
    confirm: bool,
) -> Result<()> {
    app.engine()?.reset_index(confirm)?;
    talks.forget()?;
    app.engine()?.forget_settings_backups()?;
    // An answer names files and holds text of them.
    ai.drop_question();
    ai.drop_work();
    Ok(())
}

#[command(async)]
pub fn rebuild_index(app: State<'_, App>, confirm: bool) -> Result<RebuildResult> {
    app.engine()?.rebuild_index(confirm)
}

#[command(async)]
pub fn get_storage_summary(app: State<'_, App>) -> Result<StorageSummary> {
    app.engine()?.storage_summary()
}

#[command(async)]
pub fn get_file_dates(app: State<'_, App>) -> Result<FileDates> {
    app.engine()?.with(|index| index.file_dates())
}

#[command(async)]
pub fn find_duplicates(app: State<'_, App>) -> Result<ScanJob> {
    app.engine()?.with(|index| index.find_duplicates())
}

#[command(async)]
pub fn get_duplicate_summary(app: State<'_, App>) -> Result<DuplicateSummary> {
    app.engine()?.with(|index| index.duplicate_summary())
}

#[command(async)]
pub fn list_duplicate_groups(
    app: State<'_, App>,
    cursor: Option<String>,
) -> Result<Page<DuplicateGroup>> {
    app.engine()?
        .with(|index| index.list_duplicate_groups(cursor.as_deref()))
}

#[command(async)]
pub fn list_copies(
    app: State<'_, App>,
    file_id: i64,
    cursor: Option<String>,
) -> Result<Page<CopyRow>> {
    app.engine()?
        .with(|index| index.list_copies(file_id, cursor.as_deref()))
}

#[command(async)]
pub fn get_unexpected_type(app: State<'_, App>, file_id: i64) -> Result<Option<String>> {
    app.engine()?.unexpected_type(file_id)
}

// Moving files. Every one of these is refused unless the app was built with it.

fn organiser(app: &App) -> Result<&Engine> {
    if cfg!(feature = "organise") {
        return app.engine();
    }
    Err(Error::new(
        neofile_core::ErrorCode::NotAllowed,
        "This version of Neofile does not move files.",
    ))
}

/// Folders that can be organised. `None` when this version cannot move files.
#[command(async)]
pub fn list_loose_folders(app: State<'_, App>) -> Result<Option<Vec<LooseFolder>>> {
    if !cfg!(feature = "organise") {
        return Ok(None);
    }
    app.engine()?.loose_folders().map(Some)
}

#[command(async)]
pub fn plan_moves(app: State<'_, App>, folder_id: i64, by: SortBy) -> Result<Plan> {
    organiser(&app)?.plan_moves(folder_id, by)
}

/// Moves only the files whose numbers are given, which the person saw and approved.
#[command(async)]
pub fn approve_moves(app: State<'_, App>, plan_id: i64, numbers: Vec<i64>) -> Result<ScanJob> {
    organiser(&app)?.approve_moves(plan_id, &numbers)
}

#[command(async)]
pub fn undo_change(app: State<'_, App>, change_id: i64) -> Result<ScanJob> {
    organiser(&app)?.undo_change(change_id)
}

#[command(async)]
pub fn list_changes(app: State<'_, App>, cursor: Option<String>) -> Result<Page<Change>> {
    organiser(&app)?.list_changes(cursor.as_deref())
}

#[command(async)]
pub fn list_change_items(
    app: State<'_, App>,
    change_id: i64,
    cursor: Option<String>,
) -> Result<Page<ChangeItem>> {
    organiser(&app)?.list_change_items(change_id, cursor.as_deref())
}

/// What this PC has, asked anew each time. The disk is the one that holds the index.
#[command(async)]
pub fn get_hardware(app: AppHandle) -> Result<ThisPc> {
    let data = app.path().app_local_data_dir().map_err(|_| {
        Error::new(
            neofile_core::ErrorCode::Unavailable,
            "The app's folder could not be found.",
        )
    })?;
    Ok(neofile_hardware::detect(&data).into())
}

// What uses space, and copies of the person's own data. None of these moves or deletes a file of theirs.

#[command(async)]
pub fn get_space_map(
    app: State<'_, App>,
    level: SpaceLevel,
    skip: Option<u32>,
) -> Result<SpaceMap> {
    app.engine()?
        .with(|index| index.space_map_from(level, skip.unwrap_or(0) as usize))
}

#[command(async)]
pub fn get_storage_history(app: State<'_, App>) -> Result<StorageHistory> {
    app.engine()?.with(|index| index.storage_history())
}

/// Deletes only what Neofile measured. The interface asks first.
#[command(async)]
pub fn delete_storage_history(app: State<'_, App>, confirm: bool) -> Result<()> {
    if !confirm {
        return Err(Error::new(
            neofile_core::ErrorCode::InvalidInput,
            "Deleting the storage history must be confirmed.",
        ));
    }
    app.engine()?.with(|index| index.delete_storage_history())
}

#[command(async)]
pub fn list_suggestions(app: State<'_, App>) -> Result<Vec<Suggestion>> {
    app.engine()?.with(|index| index.suggestions())
}

#[command(async)]
pub fn list_suggestion_items(
    app: State<'_, App>,
    suggestion: SuggestionKind,
    cursor: Option<String>,
) -> Result<Page<SuggestionEntry>> {
    app.engine()?
        .with(|index| index.list_suggestion(suggestion, cursor.as_deref()))
}

/// The system's dialog asks before a file is replaced. Returns false when the person cancelled.
#[command(async)]
pub fn export_data(
    app: State<'_, App>,
    window: WebviewWindow,
    choices: ExportChoices,
) -> Result<bool> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export data")
        .set_file_name("neofile-export.zip")
        .add_filter("ZIP file", &["zip"])
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(false);
    };
    engine.export_data(&on_this_pc(picked)?, choices)
}

#[command(async)]
pub fn cancel_export(app: State<'_, App>) -> Result<()> {
    app.engine()?.cancel_export();
    Ok(())
}

#[command(async)]
pub fn export_report(
    app: State<'_, App>,
    window: WebviewWindow,
    group_id: i64,
    files: bool,
    notes: bool,
    format: ReportFormat,
) -> Result<Option<usize>> {
    let engine = app.engine()?;
    let ending = format.extension();
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export report")
        .set_file_name(format!("Report.{ending}"))
        .add_filter(
            match format {
                ReportFormat::Word => "Word document",
                ReportFormat::Markdown => "Markdown",
                ReportFormat::Pdf => "PDF document",
            },
            &[ending],
        )
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let missing = engine.export_report(&on_this_pc(picked)?, group_id, files, notes, format)?;
    Ok(Some(missing))
}

// AI on this PC. Without the programs for it, the first one says `None` and the others are refused.

#[command(async)]
pub fn get_ai_status(ai: State<'_, Arc<Ai>>) -> Option<AiStatus> {
    ai.status()
}

/// Lets the person choose a model file they already have and says what it is. Copies nothing.
#[command(async)]
pub fn choose_model(ai: State<'_, Arc<Ai>>, window: WebviewWindow) -> Result<Option<ChosenModel>> {
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose an AI model file")
        .add_filter("AI models", &["gguf"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    ai.examine(&on_this_pc(picked)?).map(Some)
}

/// Copies the file that was chosen, after the person saw what it is.
#[command(async)]
pub fn add_model(handle: AppHandle, ai: State<'_, Arc<Ai>>, chosen_id: i64) -> Result<()> {
    ai.add(chosen_id, move || {
        if let Ok(engine) = handle.state::<App>().engine() {
            // Refused when search by meaning is switched off, which is fine.
            let _ = engine.with(|index| index.prepare_meaning_if_needed());
        }
    })
}

/// Downloads one model of the list, only when the person asks for it after seeing its size, licence and site.
/// The address is fixed in the program; the interface gives only the model's ID.
#[command(async)]
pub fn download_model(
    handle: AppHandle,
    ai: State<'_, Arc<Ai>>,
    voice: State<'_, Arc<Voice>>,
    model_id: String,
) -> Result<()> {
    ai.download(&model_id, voice.to_come(), move || {
        if let Ok(engine) = handle.state::<App>().engine() {
            // Refused when search by meaning is switched off, which is fine.
            let _ = engine.with(|index| index.prepare_meaning_if_needed());
        }
    })
}

/// Deletes what a stopped download left.
#[command(async)]
pub fn discard_download(ai: State<'_, Arc<Ai>>, model_id: String) -> Result<()> {
    ai.discard_download(&model_id)
}

#[command(async)]
pub fn cancel_adding_model(ai: State<'_, Arc<Ai>>, model_id: String) -> Result<()> {
    ai.cancel_adding(&model_id)
}

/// Deletes Neofile's own copy of a model. The interface asks first.
#[command(async)]
pub fn remove_model(ai: State<'_, Arc<Ai>>, model_id: String, confirm: bool) -> Result<()> {
    if !confirm {
        return Err(Error::new(
            neofile_core::ErrorCode::InvalidInput,
            "Removing a model must be confirmed.",
        ));
    }
    ai.remove(&model_id)
}

#[command(async)]
pub fn get_meaning_summary(app: State<'_, App>) -> Result<Option<MeaningSummary>> {
    app.engine()?.with(|index| index.meaning_summary())
}

#[command(async)]
pub fn prepare_meaning(app: State<'_, App>) -> Result<ScanJob> {
    app.engine()?.with(|index| index.prepare_meaning())
}

#[command(async)]
pub fn search_meaning(app: State<'_, App>, query: SearchQuery) -> Result<Page<ContentHit>> {
    app.engine()?.search_meaning(&query)
}

/// Starts on a question. The answer comes with `get_question`, and only after it was checked.
#[command(async)]
pub fn ask_question(
    handle: AppHandle,
    app: State<'_, App>,
    ai: State<'_, Arc<Ai>>,
    question: String,
    root_id: Option<i64>,
    file_id: Option<i64>,
    plain: Option<bool>,
) -> Result<QuestionView> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    let about_what = Scope {
        root: root_id,
        file: file_id,
        plain: plain.unwrap_or(false),
    };
    ai.ask(&question, about_what, &settings, move |work| {
        if let Ok(engine) = handle.state::<App>().engine() {
            work(engine);
        }
    })
}

#[command(async)]
pub fn get_question(ai: State<'_, Arc<Ai>>) -> Result<Option<QuestionView>> {
    ai.question()
}

#[command(async)]
pub fn drop_question(ai: State<'_, Arc<Ai>>) {
    ai.drop_question();
}

/// Starts on a suggestion, a summary or a request. The result comes with `get_ai_work`. Changes no file.
#[command(async)]
pub fn start_ai_work(
    handle: AppHandle,
    app: State<'_, App>,
    ai: State<'_, Arc<Ai>>,
    task: Task,
) -> Result<WorkView> {
    let settings = app.engine()?.with(|index| index.get_settings())?;
    ai.start_work(task, &settings, move |work| {
        if let Ok(engine) = handle.state::<App>().engine() {
            work(engine);
        }
    })
}

#[command(async)]
pub fn get_ai_work(ai: State<'_, Arc<Ai>>) -> Result<Option<WorkView>> {
    ai.work()
}

#[command(async)]
pub fn drop_ai_work(ai: State<'_, Arc<Ai>>) {
    ai.drop_work();
}

#[command(async)]
pub fn rename_suggested_folder(
    app: State<'_, App>,
    ai: State<'_, Arc<Ai>>,
    work_id: i64,
    folder: usize,
    name: String,
) -> Result<WorkView> {
    ai.rename_folder(app.engine()?, work_id, folder, &name)
}

/// The plan for one new name. It is approved with `approve_moves`, like every other plan.
#[command(async)]
pub fn plan_rename(app: State<'_, App>, file_id: i64, name: String) -> Result<Plan> {
    organiser(&app)?.plan_names(vec![(file_id, name)])
}
