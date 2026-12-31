//! Scans that start by themselves, recent files, former places and file rules.

use super::{App, on_this_pc, organiser};
use nearfold_core::{
    AutomaticStatus, FileRules, FormerPlace, PrivateFolder, RecentFiles, Result, Root, RuleChoices,
    RuleFolder, RulePreview, RuleSuggestions,
};
use tauri::{State, WebviewWindow, command};
use tauri_plugin_dialog::DialogExt;

#[command(async)]
pub fn get_automatic_status(app: State<'_, App>) -> Result<AutomaticStatus> {
    app.engine()?.with(|index| index.automatic_status())
}

#[command(async)]
pub fn set_watched(app: State<'_, App>, root_id: i64, on: bool) -> Result<Root> {
    app.engine()?.with(|index| index.set_watched(root_id, on))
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

/// Where files with this in their name were before, and where they may be now.
#[command(async)]
pub fn find_former_places(app: State<'_, App>, text: String) -> Result<Vec<FormerPlace>> {
    app.engine()?.with(|index| index.where_is(&text))
}

/// `None` when this version cannot move files.
#[command(async)]
pub fn list_rules(app: State<'_, App>) -> Result<Option<FileRules>> {
    if !cfg!(feature = "organise") {
        return Ok(None);
    }
    app.engine()?.with(|index| index.list_rules()).map(Some)
}

#[command(async)]
pub fn list_rule_folders(app: State<'_, App>) -> Result<Vec<RuleFolder>> {
    organiser(&app)?.with(|index| index.rule_folders())
}

/// Keeps a new rule, or a changed one. It is off until `turn_rule_on`.
#[command(async)]
pub fn save_rule(app: State<'_, App>, rule_id: Option<i64>, choices: RuleChoices) -> Result<i64> {
    organiser(&app)?.with(|index| index.save_rule(rule_id, &choices))
}

#[command(async)]
pub fn delete_rule(app: State<'_, App>, rule_id: i64) -> Result<()> {
    organiser(&app)?.with(|index| index.delete_rule(rule_id))
}

#[command(async)]
pub fn preview_rule(app: State<'_, App>, choices: RuleChoices) -> Result<RulePreview> {
    organiser(&app)?.preview_rule(&choices)
}

#[command(async)]
pub fn cancel_rule_preview(app: State<'_, App>) -> Result<()> {
    organiser(&app)?.cancel_rule_preview();
    Ok(())
}

/// Needs the number of a complete preview of exactly this rule.
#[command(async)]
pub fn turn_rule_on(app: State<'_, App>, rule_id: i64, preview_id: i64) -> Result<()> {
    organiser(&app)?.turn_rule_on(rule_id, preview_id)
}

#[command(async)]
pub fn turn_rule_off(app: State<'_, App>, rule_id: i64) -> Result<()> {
    organiser(&app)?.with(|index| index.turn_rule_off(rule_id))
}

/// Its plan is approved with `approve_moves`, like any other.
#[command(async)]
pub fn get_rule_suggestions(app: State<'_, App>, root_id: i64) -> Result<RuleSuggestions> {
    organiser(&app)?.rule_suggestions(root_id)
}

#[command(async)]
pub fn dismiss_rule_files(app: State<'_, App>, file_ids: Vec<i64>) -> Result<()> {
    organiser(&app)?.with(|index| index.dismiss_rule_files(&file_ids))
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
