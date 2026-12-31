//! The vault and the lock of the app. No command takes a path: folders come from the system's own dialog.

use super::{App, on_this_pc};
use crate::vault::{AddReport, LockView, SecretKind, VaultText, VaultView, Vaults};
use crate::voice::Voice;
use nearfold_core::{Error, ErrorCode, Result};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{State, WebviewWindow, command};
use tauri_plugin_dialog::DialogExt;

type Held<'a> = State<'a, Arc<Vaults>>;

/// The commands that work while Nearfold is locked. Everything else is refused in one place, in `main`.
pub const WHILE_LOCKED: [&str; 2] = ["get_lock", "unlock_app"];

fn pick(window: &WebviewWindow, title: &str) -> Result<Option<PathBuf>> {
    let picked = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .blocking_pick_folder();
    picked.map(on_this_pc).transpose()
}

fn approved(confirm: bool) -> Result<()> {
    if confirm {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidInput,
        "Deleting a file must be confirmed.",
    ))
}

#[command(async)]
pub fn get_lock(vaults: Held<'_>) -> LockView {
    vaults.lock_view()
}

#[command(async)]
pub fn unlock_app(vaults: Held<'_>, kind: SecretKind, secret: String) -> Result<()> {
    vaults.unlock_app(kind, &secret)
}

#[command(async)]
pub fn lock_app(vaults: Held<'_>, voice: State<'_, Arc<Voice>>) {
    voice.cancel();
    vaults.lock_app();
    vaults.lock();
}

#[command(async)]
pub fn set_app_lock(vaults: Held<'_>, on: bool) -> Result<()> {
    vaults.set_app_lock(on)
}

/// The window says that someone is using it.
#[command(async)]
pub fn still_here(vaults: Held<'_>) {
    vaults.used();
}

#[command(async)]
pub fn get_vault(vaults: Held<'_>) -> VaultView {
    vaults.view()
}

/// Returns the recovery key, or nothing when no folder was picked.
#[command(async)]
pub fn create_vault(
    app: State<'_, App>,
    vaults: Held<'_>,
    window: WebviewWindow,
    password: String,
) -> Result<Option<String>> {
    let engine = app.engine()?;
    let Some(folder) = pick(&window, "Choose where to make the vault")? else {
        return Ok(None);
    };
    vaults.create(engine, &folder, &password).map(Some)
}

#[command(async)]
pub fn choose_vault(vaults: Held<'_>, window: WebviewWindow) -> Result<bool> {
    let Some(folder) = pick(&window, "Choose the folder of the vault")? else {
        return Ok(false);
    };
    vaults.choose(&folder).map(|()| true)
}

#[command(async)]
pub fn forget_vault(vaults: Held<'_>) -> Result<()> {
    vaults.forget()
}

#[command(async)]
pub fn confirm_recovery(vaults: Held<'_>, key: String) -> Result<()> {
    vaults.confirm(&key)
}

#[command(async)]
pub fn unlock_vault(
    app: State<'_, App>,
    vaults: Held<'_>,
    kind: SecretKind,
    secret: String,
) -> Result<()> {
    vaults.unlock(app.engine()?, kind, &secret)
}

#[command(async)]
pub fn lock_vault(vaults: Held<'_>) {
    vaults.lock();
}

#[command(async)]
pub fn set_vault_idle(vaults: Held<'_>, minutes: u32) -> Result<()> {
    vaults.set_idle(minutes)
}

#[command(async)]
pub fn change_vault_password(
    vaults: Held<'_>,
    kind: SecretKind,
    secret: String,
    password: String,
) -> Result<()> {
    vaults.set_password(kind, &secret, &password)
}

#[command(async)]
pub fn new_recovery_key(vaults: Held<'_>, password: String) -> Result<String> {
    vaults.new_recovery_key(&password)
}

#[command(async)]
pub fn add_to_vault(
    app: State<'_, App>,
    vaults: Held<'_>,
    file_ids: Vec<i64>,
) -> Result<AddReport> {
    vaults.add(app.engine()?, &file_ids)
}

#[command(async)]
pub fn cancel_vault_work(vaults: Held<'_>) {
    vaults.cancel();
}

#[command(async)]
pub fn remove_original(
    app: State<'_, App>,
    vaults: Held<'_>,
    item_id: String,
    file_id: i64,
    confirm: bool,
) -> Result<()> {
    approved(confirm)?;
    vaults.remove_original(app.engine()?, &item_id, file_id)
}

#[command(async)]
pub fn read_vault_text(vaults: Held<'_>, item_id: String) -> Result<VaultText> {
    vaults.text(&item_id)
}

/// Returns where the copy is, or nothing when no folder was picked.
#[command(async)]
pub fn save_vault_copy(
    vaults: Held<'_>,
    window: WebviewWindow,
    item_id: String,
) -> Result<Option<String>> {
    let Some(folder) = pick(&window, "Choose where to save the copy")? else {
        return Ok(None);
    };
    vaults.save_copy(&item_id, &folder).map(Some)
}

#[command(async)]
pub fn remove_from_vault(vaults: Held<'_>, item_id: String, confirm: bool) -> Result<()> {
    approved(confirm)?;
    vaults.remove(&item_id)
}
