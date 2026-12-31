//! What this version is, what is inside it, and whether there is a newer one.

use super::App;
use nearfold_core::{Error, ErrorCode, Result};
use nearfold_model_download::release;
use serde::Serialize;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Manager, State, command};

/// The text is about 1 MB. A file much larger than that is not ours.
const LONGEST: u64 = 16 << 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    version: &'static str,
    /// Whether the licences of the parts came with this version. A build from source has none.
    licences: bool,
}

#[command(async)]
pub fn get_about(app: AppHandle) -> About {
    About {
        version: env!("CARGO_PKG_VERSION"),
        licences: licences(&app).is_some_and(|file| file.is_file()),
    }
}

/// The licences of everything inside Nearfold, as text.
#[command(async)]
pub fn read_licences(app: AppHandle) -> Result<String> {
    let ours = licences(&app).and_then(|file| {
        let mut text = read(&file)?;
        // The AppImage also carries libraries of the system it was built on.
        if let Some(more) = read(&file.with_file_name("LINUX-LIBRARIES.txt")) {
            text.push('\n');
            text.push_str(&more);
        }
        Some(text)
    });
    ours.ok_or_else(|| {
        Error::new(
            ErrorCode::NotFound,
            "The list of licences did not come with this version.",
        )
    })
}

fn licences(app: &AppHandle) -> Option<std::path::PathBuf> {
    let folder = app.path().resource_dir().ok()?;
    Some(folder.join("licences").join("THIRD-PARTY-NOTICES.txt"))
}

fn read(file: &Path) -> Option<String> {
    let found = fs::symlink_metadata(file).ok()?;
    (found.is_file() && found.len() <= LONGEST)
        .then(|| fs::read(file).ok())
        .flatten()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    /// A version later than this one, or null.
    newer: Option<String>,
}

/// Asks GitHub. `pressed` is false when Nearfold asks by itself, which needs the setting.
#[command(async)]
pub fn check_for_update(app: State<'_, App>, pressed: bool) -> Result<Update> {
    if !pressed {
        let settings = app.engine()?.with(|index| index.get_settings())?;
        if settings
            .get("privacy.updateCheck")
            .is_none_or(|on| on != "on")
        {
            return Err(Error::new(
                ErrorCode::NotAllowed,
                "Checking for updates is switched off.",
            ));
        }
    }
    let newest = release::newest().map_err(|_| {
        Error::new(
            ErrorCode::Unavailable,
            "GitHub could not be asked for the newest version. Try again later.",
        )
    })?;
    Ok(Update {
        newer: newest.filter(|newest| release::is_newer(newest, env!("CARGO_PKG_VERSION"))),
    })
}

/// Opens the page with all versions in the person's browser.
#[command(async)]
pub fn open_releases() -> Result<()> {
    nearfold_core::open_web_page(release::RELEASES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_file_of_a_sensible_size_is_shown() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("notices.txt");
        assert_eq!(read(&file), None);
        fs::write(&file, b"MIT \xff").unwrap();
        assert_eq!(read(&file).unwrap(), "MIT \u{fffd}");
        fs::File::create(&file)
            .unwrap()
            .set_len(LONGEST + 1)
            .unwrap();
        assert_eq!(read(&file), None);
        assert_eq!(read(folder.path()), None);
    }
}
