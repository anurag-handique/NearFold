//! What the interface can ask about single documents beyond their text: tables, ZIP files, versions and links.

use super::{App, on_this_pc};
use nearfold_core::{Result, TableExport, TableList};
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
