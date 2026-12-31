//! Scans at set times, and recent files.

use super::{App, on_this_pc};
use nearfold_core::{AutomaticStatus, PrivateFolder, RecentFiles, Result};
use tauri::{State, WebviewWindow, command};
use tauri_plugin_dialog::DialogExt;

#[command(async)]
pub fn get_automatic_status(app: State<'_, App>) -> Result<AutomaticStatus> {
    app.engine()?.with(|index| index.automatic_status())
}

/// Without a number of minutes the pause lasts until `resume_automatic`.
#[command(async)]
pub fn pause_automatic(app: State<'_, App>, minutes: Option<u32>) -> Result<()> {
    app.engine()?.with(|index| index.pause_automatic(minutes))
}

#[command(async)]
pub fn resume_automatic(app: State<'_, App>) -> Result<()> {
    app.engine()?.with(|index| index.resume_automatic())
}

#[command(async)]
pub fn get_recent_files(app: State<'_, App>) -> Result<RecentFiles> {
    app.engine()?.with(|index| index.recent_files())
}

/// Clears the record of files that were opened from Nearfold.
#[command(async)]
pub fn forget_opened_files(app: State<'_, App>) -> Result<()> {
    app.engine()?.with(|index| index.forget_opened_files())
}

#[command(async)]
pub fn list_private_folders(app: State<'_, App>) -> Result<Vec<PrivateFolder>> {
    app.engine()?.with(|index| index.list_private_folders())
}

/// Opens the system's folder picker here, so the interface never handles a path it could change. Returns
/// false when the person cancelled.
#[command(async)]
pub fn add_private_folder(app: State<'_, App>, window: WebviewWindow) -> Result<bool> {
    let engine = app.engine()?;
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a folder to leave out of recent files")
        .blocking_pick_folder();
    let Some(picked) = picked else {
        return Ok(false);
    };
    let path = on_this_pc(picked)?;
    engine.with(|index| index.add_private_folder(&path))?;
    Ok(true)
}

#[command(async)]
pub fn remove_private_folder(app: State<'_, App>, folder_id: i64) -> Result<()> {
    app.engine()?
        .with(|index| index.remove_private_folder(folder_id))
}
