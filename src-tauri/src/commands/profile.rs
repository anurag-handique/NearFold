//! The name, birth date and picture of the person.

use super::on_this_pc;
use crate::profile::{Picture, Profile, Profiles, read_picture};
use nearfold_core::Result;
use tauri::ipc::Response;
use tauri::{State, WebviewWindow, command};
use tauri_plugin_dialog::DialogExt;

#[command(async)]
pub fn get_profile(profiles: State<'_, Profiles>) -> Option<Profile> {
    profiles.get()
}

#[command(async)]
pub fn save_profile(
    profiles: State<'_, Profiles>,
    name: String,
    birth_date: Option<String>,
    picture: Option<Picture>,
) -> Result<Profile> {
    profiles.save(&name, birth_date, picture)
}

#[command(async)]
pub fn finish_setup(profiles: State<'_, Profiles>) -> Result<Profile> {
    profiles.finish()
}

/// The picked picture as it is, for the window to cut and shrink. Empty when nothing was picked.
#[command(async)]
pub fn choose_picture(window: WebviewWindow) -> Result<Response> {
    let picked = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a picture of you")
        .add_filter("Pictures", &["jpg", "jpeg", "png", "webp"])
        .blocking_pick_file();
    let bytes = match picked {
        Some(picked) => read_picture(&on_this_pc(picked)?)?,
        None => Vec::new(),
    };
    Ok(Response::new(bytes))
}
