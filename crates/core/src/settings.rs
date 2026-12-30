//! Settings that stage 1a uses. Keys and defaults are listed in docs/SETTINGS.md.

use crate::error::{Error, Result};
use rusqlite::{Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    SkipSystem,
    SkipHidden,
    RedactLogs,
}

impl Setting {
    pub(crate) const ALL: [Self; 3] = [Self::SkipSystem, Self::SkipHidden, Self::RedactLogs];

    /// Unknown keys are refused.
    pub fn from_key(key: &str) -> Result<Self> {
        match key {
            "scan.skipSystem" => Ok(Self::SkipSystem),
            "scan.skipHidden" => Ok(Self::SkipHidden),
            "privacy.redactLogs" => Ok(Self::RedactLogs),
            _ => Err(Error::invalid("There is no setting with that name.")),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::SkipSystem => "scan.skipSystem",
            Self::SkipHidden => "scan.skipHidden",
            Self::RedactLogs => "privacy.redactLogs",
        }
    }
}

/// Every setting in this stage is on unless the person turned it off.
pub fn get(connection: &Connection, setting: Setting) -> Result<bool> {
    let value: Option<String> = connection
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [setting.key()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value.as_deref() != Some("off"))
}

pub fn set(connection: &Connection, setting: Setting, on: bool) -> Result<()> {
    connection.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        (setting.key(), if on { "on" } else { "off" }),
    )?;
    Ok(())
}
