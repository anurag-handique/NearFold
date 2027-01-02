//! Settings as a small file: saved for another PC, and read back with the person's agreement.
//!
//! The file never holds approved folders, results or anything else from the index. Skip rules can hold
//! names of folders, so they are only included when the person asks for that.

use crate::error::{Error, ErrorCode, Result};
use crate::platform::{self, Kind};
use crate::policy::{self, ExclusionKind};
use crate::settings;
use crate::types::{ImportPreview, SettingChange, SkipRule};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

const FORMAT: &str = "neofile-settings";
/// Files written while the app was called Nearfold.
const FORMER_FORMAT: &str = "nearfold-settings";
const VERSION: u32 = 1;
/// Far more than a real file needs.
const MAX_BYTES: u64 = 256 * 1024;
const MAX_RULES: usize = 1000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Contents {
    format: String,
    version: u32,
    settings: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skip_rules: Vec<SkipRule>,
}

/// A file that was read and found to be right in every part. Nothing has changed yet.
pub struct Import {
    settings: BTreeMap<String, String>,
    rules: Vec<SkipRule>,
}

pub fn export(connection: &Connection, with_rules: bool) -> Result<String> {
    let skip_rules = if with_rules {
        policy::list_exclusions(connection)?
            .into_iter()
            // A rule for one folder means nothing without that folder.
            .filter(|rule| rule.root_id.is_none())
            .map(|rule| SkipRule {
                kind: rule.kind,
                pattern: rule.pattern,
            })
            .collect()
    } else {
        Vec::new()
    };
    let contents = Contents {
        format: FORMAT.into(),
        version: VERSION,
        settings: settings::all(connection)?
            .into_iter()
            .filter(|(key, _)| settings::is_choice(key))
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
        skip_rules,
    };
    serde_json::to_string_pretty(&contents)
        .map(|text| text + "\n")
        .map_err(|_| Error::new(ErrorCode::Internal, "The settings could not be written."))
}

/// Writes the file at the place that the person chose in the system's dialog, which has asked them about
/// replacing a file. The old file stays whole until the new one is complete.
pub fn save(path: &Path, text: &str, data: &Path) -> Result<()> {
    let refused = |message| Err(Error::new(ErrorCode::NotAllowed, message));
    if !path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return refused("Choose a file name that ends in .json.");
    }
    let folder = path.parent().map(fs::canonicalize).transpose()?;
    if folder.is_none_or(|folder| Path::new(&platform::display_path(&folder)).starts_with(data)) {
        return refused("Choose a place outside Neofile's own folder.");
    }
    let unfinished = path.with_extension(format!("{}.part", std::process::id()));
    let result = fs::File::create_new(&unfinished)
        .and_then(|mut file| {
            std::io::Write::write_all(&mut file, text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&unfinished, path));
    if let Err(error) = result {
        // Only a file made here: if it was there before, making it failed.
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            let _ = fs::remove_file(&unfinished);
        }
        return Err(Error::new(
            ErrorCode::Unavailable,
            "The file could not be saved there. Choose another place.",
        ));
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<Import> {
    let unreadable = || Error::new(ErrorCode::Unavailable, "That file could not be read.");
    let (file, _) = platform::open_to_read(path).map_err(|_| unreadable())?;
    let facts = platform::facts(&file).map_err(|_| unreadable())?;
    if facts.kind != Kind::File {
        return Err(unreadable());
    }
    if platform::is_cloud_only(facts.attributes) {
        return Err(Error::new(
            ErrorCode::NotAllowed,
            "That file is stored only in the cloud. Download it first.",
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(not_settings());
    }
    parse(&bytes)
}

fn not_settings() -> Error {
    Error::invalid("That is not a file with Neofile settings. Nothing was changed.")
}

/// Everything is checked here, so that a file is taken as a whole or not at all.
pub fn parse(bytes: &[u8]) -> Result<Import> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(not_settings());
    }
    // Some editors put this mark in front of the text.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let version = serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .filter(|value| value["format"] == FORMAT || value["format"] == FORMER_FORMAT)
        .and_then(|value| value["version"].as_u64())
        .ok_or_else(not_settings)?;
    let newer = || {
        Error::invalid(
            "The file has settings that this version of Neofile does not know. Nothing was changed.",
        )
    };
    if version != u64::from(VERSION) {
        return Err(newer());
    }
    let contents: Contents = serde_json::from_slice(bytes).map_err(|_| not_settings())?;
    for (key, value) in &contents.settings {
        if !settings::is_choice(key) || !settings::is_valid(key, value) {
            return Err(newer());
        }
    }
    if contents.skip_rules.len() > MAX_RULES {
        return Err(not_settings());
    }
    let mut rules: Vec<SkipRule> = Vec::new();
    for rule in contents.skip_rules {
        let pattern = policy::clean_pattern(rule.kind, &rule.pattern).map_err(|_| {
            Error::invalid(
                "The file has a skip rule that cannot be used here. Nothing was changed.",
            )
        })?;
        let rule = SkipRule { pattern, ..rule };
        if !rules
            .iter()
            .any(|known| same(known, rule.kind, &rule.pattern))
        {
            rules.push(rule);
        }
    }
    Ok(Import {
        settings: contents.settings,
        rules,
    })
}

fn same(rule: &SkipRule, kind: ExclusionKind, pattern: &str) -> bool {
    rule.kind == kind && platform::compare_key(&rule.pattern) == platform::compare_key(pattern)
}

/// What the file would change, compared with what is set now.
pub fn preview(connection: &Connection, import: &Import, id: i64) -> Result<ImportPreview> {
    let now = settings::all(connection)?;
    let changes = import
        .settings
        .iter()
        .filter_map(|(key, to)| {
            let (key, from) = now.get_key_value(key.as_str())?;
            (from != to).then(|| SettingChange {
                key,
                from: from.clone(),
                to: to.clone(),
                weaker: settings::is_weaker(key, to),
            })
        })
        .collect();
    let known = policy::list_exclusions(connection)?;
    let rules = import
        .rules
        .iter()
        .filter(|rule| {
            !known
                .iter()
                .any(|old| old.root_id.is_none() && same(rule, old.kind, &old.pattern))
        })
        .cloned()
        .collect();
    Ok(ImportPreview { id, changes, rules })
}

/// Makes the changes. The caller holds a transaction, so they happen together or not at all. Skip rules
/// are only ever added. A change that protects less is left out unless the person agreed to it.
pub fn apply(connection: &Connection, import: &Import, allow_weaker: bool) -> Result<()> {
    let preview = preview(connection, import, 0)?;
    for change in preview.changes {
        if allow_weaker || !change.weaker {
            settings::set(connection, change.key, &change.to)?;
        }
    }
    let mut insert = connection
        .prepare("INSERT INTO exclusions (root_id, kind, pattern) VALUES (NULL, ?1, ?2)")?;
    for rule in preview.rules {
        insert.execute((rule.kind.as_str(), rule.pattern))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(text: &str) {
        assert!(parse(text.as_bytes()).is_err(), "{text}");
    }

    #[test]
    fn a_file_is_refused_if_any_part_of_it_is_wrong() {
        let file = |version: &str, settings: &str, rest: &str| {
            format!(
                r#"{{"format":"neofile-settings","version":{version},"settings":{{{settings}}}{rest}}}"#
            )
        };
        assert!(parse(file("1", "", "").as_bytes()).is_ok());
        assert!(parse(format!("\u{feff}{}", file("1", "", "")).as_bytes()).is_ok());
        // Written while the app was called Nearfold.
        assert!(parse(br#"{"format":"nearfold-settings","version":1,"settings":{}}"#).is_ok());
        for text in [
            "",
            "{}",
            "[]",
            "null",
            "MZ\0\0",
            r#"{"format":"other","version":1}"#,
        ] {
            refused(text);
        }
        refused(&file("2", "", ""));
        refused(&file("1", r#""appearance.theme":"purple""#, ""));
        refused(&file("1", r#""appearance.theme":1"#, ""));
        refused(&file(
            "1",
            r#""appearance.theme":"dark","unknown.key":"on""#,
            "",
        ));
        // Kept by the app itself and not a setting.
        refused(&file("1", r#""general.welcomeDone":"on""#, ""));
        refused(&file("1", r#""window.place":"0 0 1 1 0""#, ""));
        // Folders cannot come in with a file.
        refused(&file("1", "", r#","folders":["C:\\"]"#));
        refused(&file(
            "1",
            "",
            r#","skipRules":[{"kind":"dir_name","pattern":"a/b"}]"#,
        ));
        refused(&file(
            "1",
            "",
            r#","skipRules":[{"kind":"other","pattern":"a"}]"#,
        ));
        refused(&"[".repeat(200_000));
    }
}
