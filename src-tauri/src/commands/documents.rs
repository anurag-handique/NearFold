//! What the interface can ask about single documents beyond their text: tables, ZIP files, versions and links.

use super::{App, on_this_pc};
use nearfold_core::{
    ExtractPlan, ExtractProgress, ExtractReport, Page, Result, SystemLauncher, TableExport,
    TableList, VersionGroup,
};
use tauri::{State, WebviewWindow, command};
use tauri_plugin_dialog::DialogExt;

#[command(async)]
pub fn list_tables(app: State<'_, App>, file_id: i64) -> Result<TableList> {
    app.engine()?.list_tables(file_id)
}

/// The system's dialog asks before a file is replaced. Returns `None` when the person cancelled.
#[command(async)]
pub fn export_table(
    app: State<'_, App>,
    window: WebviewWindow,
    file_id: i64,
    number: usize,
) -> Result<Option<TableExport>> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export table")
        .set_file_name(engine.table_file_name(file_id, number)?)
        .add_filter("CSV", &["csv"])
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    engine
        .export_table(file_id, number, &on_this_pc(picked)?)
        .map(Some)
}

/// The system's folder picker chooses where to. Returns `None` when the person cancelled. Changes nothing.
#[command(async)]
pub fn plan_extract(
    app: State<'_, App>,
    window: WebviewWindow,
    file_id: i64,
    chosen: Vec<String>,
) -> Result<Option<ExtractPlan>> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose where to extract to")
        .blocking_pick_folder();
    let Some(picked) = picked else {
        return Ok(None);
    };
    engine
        .plan_extract(file_id, &chosen, &on_this_pc(picked)?)
        .map(Some)
}

#[command(async)]
pub fn approve_extract(app: State<'_, App>, plan_id: i64) -> Result<ExtractReport> {
    app.engine()?.approve_extract(plan_id)
}

#[command(async)]
pub fn cancel_extract(app: State<'_, App>) -> Result<()> {
    app.engine()?.cancel_extract();
    Ok(())
}

#[command(async)]
pub fn get_extract_progress(app: State<'_, App>) -> Result<Option<ExtractProgress>> {
    Ok(app.engine()?.extract_progress())
}

#[command(async)]
pub fn reveal_extracted(app: State<'_, App>) -> Result<()> {
    app.engine()?.reveal_extracted(&SystemLauncher)
}

#[command(async)]
pub fn list_versions(app: State<'_, App>, cursor: Option<String>) -> Result<Page<VersionGroup>> {
    app.engine()?.list_versions(cursor.as_deref())
}

#[command(async)]
pub fn set_versions_apart(
    app: State<'_, App>,
    file_id: i64,
    others: Vec<i64>,
    apart: bool,
) -> Result<()> {
    app.engine()?.set_versions_apart(file_id, &others, apart)
}
