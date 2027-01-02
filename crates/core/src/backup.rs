//! Copies of the settings that are written by themselves, in Neofile's own folder. They hold what an exported file
//! holds without skip rules, so nothing about folders or files.

use crate::engine::Engine;
use crate::error::{Error, ErrorCode, Result};
use crate::platform;
use crate::scanner::lock;
use crate::settings;
use crate::transfer;
use crate::types::ImportPreview;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

const MOST: usize = 10;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsBackup {
    /// When it was written, which is its name too.
    pub at_ms: i64,
}

impl Engine {
    fn backups(&self) -> PathBuf {
        self.data().join("settings-backups")
    }

    /// The newest first.
    pub fn list_settings_backups(&self) -> Vec<SettingsBackup> {
        let mut found: Vec<_> = fs::read_dir(self.backups())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let at_ms = name.strip_suffix(".json")?.parse().ok()?;
                Some(SettingsBackup { at_ms })
            })
            .collect();
        found.sort_by_key(|backup| -backup.at_ms);
        found
    }

    /// Writes a copy when the last one is as old as the person chose and something has changed since.
    pub fn back_up_settings_if_due(&self) -> Result<bool> {
        let every = match self
            .with(|index| index.setting(settings::BACKUP))?
            .as_deref()
        {
            Some("day") => DAY_MS,
            Some("week") => 7 * DAY_MS,
            _ => return Ok(false),
        };
        let now = platform::now_ns() / 1_000_000;
        let last = self.list_settings_backups().first().map(|last| last.at_ms);
        // A clock that was put back must not stop them for good.
        if last.is_some_and(|last| (0..every).contains(&(now - last))) {
            return Ok(false);
        }
        self.back_up_settings()
    }

    /// Writes a copy now. Returns false when the last one is the same.
    pub fn back_up_settings(&self) -> Result<bool> {
        let _one = lock(&self.backup);
        let text = self.with(|index| index.export_settings(false))?;
        let known = self.list_settings_backups();
        let file = |at_ms: i64| self.backups().join(format!("{at_ms}.json"));
        if known
            .first()
            .is_some_and(|last| fs::read_to_string(file(last.at_ms)).is_ok_and(|old| old == text))
        {
            return Ok(false);
        }
        let failed = |_| Error::new(ErrorCode::Unavailable, "The copy could not be written.");
        platform::create_private_folder(&self.backups()).map_err(failed)?;
        let path = file(platform::now_ns() / 1_000_000);
        let unfinished = path.with_extension("part");
        fs::File::create(&unfinished)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&unfinished, &path))
            .map_err(failed)?;
        for old in known.iter().skip(MOST - 1) {
            let _ = fs::remove_file(file(old.at_ms));
        }
        Ok(true)
    }

    /// Says what going back to a copy would change. Changes nothing.
    pub fn read_settings_backup(&self, at_ms: i64) -> Result<ImportPreview> {
        if !self
            .list_settings_backups()
            .contains(&SettingsBackup { at_ms })
        {
            return Err(Error::new(ErrorCode::NotFound, "That copy is gone."));
        }
        self.read_import(&self.backups().join(format!("{at_ms}.json")))
    }

    pub fn forget_settings_backups(&self) -> Result<()> {
        match fs::remove_dir_all(self.backups()) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Error::new(
                ErrorCode::Unavailable,
                "The copies of the settings could not be deleted.",
            )),
            _ => Ok(()),
        }
    }

    /// The settings as text, as in an exported file.
    pub fn settings_text(&self) -> Result<String> {
        self.with(|index| index.export_settings(false))
    }

    /// Says what a text with settings would change. Changes nothing.
    pub fn read_settings_text(&self, text: &str) -> Result<ImportPreview> {
        self.keep_import(transfer::parse(text.as_bytes())?)
    }
}
