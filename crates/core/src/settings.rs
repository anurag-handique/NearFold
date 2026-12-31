//! Every setting that works in this version, with its choices. The first choice is the default.
//! Listed in docs/SETTINGS.md. Most are only remembered here for the interface; the constants below
//! name the ones that this crate applies itself.

use crate::error::{Error, Result};
use crate::scanner::{Limits, Mode};
use crate::types::WindowPlace;
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};

pub const SKIP_SYSTEM: &str = "scan.skipSystem";
pub const SKIP_HIDDEN: &str = "scan.skipHidden";
pub const REDACT_LOGS: &str = "privacy.redactLogs";
pub const INCLUDE_OFFLINE: &str = "search.includeOffline";
/// Whether the text inside documents is read, kept in the index and searched.
pub const CONTENTS: &str = "search.contents";
/// Whether documents can also be found by what they mean. Needs a model file and the text of documents.
pub const MEANING: &str = "search.meaning";
/// Whether questions can be put to an AI model on this PC. Only the app applies it and the next two.
const ASSISTANT: &str = "assistant.on";
/// The languages in which scanned pages are read, by Tesseract's codes, or "off".
pub const SCANS: &str = "scan.ocr";
/// Whether photos and other pictures are read too, in the same languages.
pub const PHOTOS: &str = "scan.photos";
/// How hard background work may push.
pub const MODE: &str = "performance.mode";
const ECO_ON_BATTERY: &str = "performance.ecoOnBattery";
/// Linux has no simple way to ask, so there it is not a setting.
#[cfg(windows)]
const PAUSE_FULL_SCREEN: &str = "performance.pauseFullScreen";
/// The most memory, in MB, for each of the programs that read documents. By itself: what the reader is made for.
const MEMORY: &str = "performance.memoryLimit";
/// "off", or a start and an end such as "09:00-18:00".
const QUIET_HOURS: &str = "performance.quietHours";
pub const NOTIFY_DONE: &str = "notify.scanDone";
pub const NOTIFY_PROBLEMS: &str = "notify.problems";
pub const NOTIFY_NAMES: &str = "notify.showNames";
pub const REMEMBER_WINDOW: &str = "general.rememberWindow";
/// Holds the name of a screen, which only the interface knows.
const LAST_SCREEN: &str = "general.lastScreen";
/// Shortcuts that were changed, such as "search:ctrl+j details:ctrl+shift+d".
const SHORTCUTS: &str = "shortcuts.keys";
const WELCOME_DONE: &str = "general.welcomeDone";
/// Not a setting: never listed, and `set` refuses it.
const WINDOW_PLACE: &str = "window.place";

const ON: &[&str] = &["on", "off"];
const OFF: &[&str] = &["off", "on"];
const SETTINGS: &[(&str, &[&str])] = &[
    ("general.startScreen", &["overview", "files", "last"]),
    (REMEMBER_WINDOW, ON),
    ("general.doubleClick", &["open", "reveal"]),
    ("general.showExtensions", ON),
    ("general.formats", &["system", "fixed"]),
    (WELCOME_DONE, OFF),
    (LAST_SCREEN, &["overview"]),
    ("appearance.theme", &["system", "light", "dark"]),
    ("appearance.accent", &["blue", "pine", "clay", "graphite"]),
    ("appearance.density", &["comfortable", "compact"]),
    ("appearance.textSize", &["100", "115", "130", "150"]),
    ("appearance.detailsPane", ON),
    ("appearance.sidebar", &["names", "icons"]),
    ("appearance.reduceMotion", &["system", "on"]),
    ("search.sort", &["relevance", "name", "size", "modified"]),
    (INCLUDE_OFFLINE, ON),
    (CONTENTS, ON),
    (MEANING, OFF),
    (ASSISTANT, OFF),
    ("assistant.model", &["fast", "careful"]),
    ("assistant.style", &["normal", "short", "detailed"]),
    ("scan.onOpen", ON),
    (SCANS, &["off", "eng", "eng+hin"]),
    (PHOTOS, OFF),
    (SKIP_SYSTEM, ON),
    (SKIP_HIDDEN, ON),
    (REDACT_LOGS, ON),
    (MODE, &["balanced", "eco", "performance"]),
    (ECO_ON_BATTERY, ON),
    #[cfg(windows)]
    (PAUSE_FULL_SCREEN, ON),
    (QUIET_HOURS, &["off"]),
    (MEMORY, &["auto", "1024", "512", "256"]),
    (NOTIFY_DONE, OFF),
    (NOTIFY_PROBLEMS, ON),
    (NOTIFY_NAMES, OFF),
    (SHORTCUTS, &["none"]),
];

/// Something the person chooses, unlike what the app only remembers for itself.
pub fn is_choice(key: &str) -> bool {
    key != LAST_SCREEN && key != WELCOME_DONE && SETTINGS.iter().any(|(known, _)| *known == key)
}

pub fn is_valid(key: &str, value: &str) -> bool {
    SETTINGS
        .iter()
        .any(|(known, choices)| *known == key && allows(known, choices, value))
}

/// Whether this value hides or protects less than the usual one.
pub fn is_weaker(key: &str, value: &str) -> bool {
    let guards = [SKIP_SYSTEM, SKIP_HIDDEN, REDACT_LOGS];
    guards.contains(&key) && value == "off"
        || [NOTIFY_NAMES, CONTENTS, MEANING, ASSISTANT, PHOTOS].contains(&key) && value == "on"
        || key == SCANS && value != "off"
}

/// Puts every choice back to its default. What the app remembers for itself stays.
pub fn reset(connection: &Connection) -> Result<()> {
    for (key, _) in SETTINGS.iter().filter(|(key, _)| is_choice(key)) {
        connection.execute("DELETE FROM app_settings WHERE key = ?1", [key])?;
    }
    Ok(())
}

fn allows(key: &str, choices: &[&str], value: &str) -> bool {
    if key == LAST_SCREEN {
        return (1..=24).contains(&value.len())
            && value.bytes().all(|letter| letter.is_ascii_lowercase());
    }
    choices.contains(&value)
        || key == SHORTCUTS && are_shortcuts(value)
        || key == QUIET_HOURS && quiet_hours(value).is_some()
}

/// Two different times of the day, in minutes since midnight.
fn quiet_hours(value: &str) -> Option<(u16, u16)> {
    let time = |text: &str| -> Option<u16> {
        let (hour, minute) = text.split_once(':')?;
        let two = |part: &str, most: u16| -> Option<u16> {
            let plain = part.len() == 2 && part.bytes().all(|digit| digit.is_ascii_digit());
            let number = part.parse().ok().filter(|number| *number <= most);
            number.filter(|_| plain)
        };
        Some(two(hour, 23)? * 60 + two(minute, 59)?)
    };
    let (start, end) = value.split_once('-')?;
    Some((time(start)?, time(end)?)).filter(|(start, end)| start != end)
}

/// Only the interface knows the actions. Here, no action and no keys may come twice, and Ctrl is needed,
/// so that no shortcut gets in the way of typing.
fn are_shortcuts(value: &str) -> bool {
    let (mut actions, mut taken) = (BTreeSet::new(), BTreeSet::new());
    value.len() <= 1000
        && value.split(' ').all(|part| {
            let Some((action, keys)) = part.split_once(':') else {
                return false;
            };
            let key = keys.strip_prefix("ctrl+").map(|key| {
                key.strip_prefix("shift+")
                    .filter(|key| !key.is_empty())
                    .unwrap_or(key)
            });
            (1..=24).contains(&action.len())
                && action.bytes().all(|letter| letter.is_ascii_lowercase())
                && key.is_some_and(|key| {
                    key == "enter" || key.chars().count() == 1 && !key.contains(char::is_control)
                })
                && actions.insert(action)
                && taken.insert(keys)
        })
}

fn read(connection: &Connection, key: &str) -> Result<Option<String>> {
    Ok(connection
        .prepare_cached("SELECT value FROM app_settings WHERE key = ?1")?
        .query_row([key], |row| row.get(0))
        .optional()?)
}

fn write(connection: &Connection, key: &str, value: &str) -> Result<()> {
    connection.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        (key, value),
    )?;
    Ok(())
}

/// A stored value that is no longer a choice counts as the default.
pub fn all(connection: &Connection) -> Result<BTreeMap<&'static str, String>> {
    SETTINGS
        .iter()
        .map(|(key, choices)| {
            let value = read(connection, key)?.filter(|value| allows(key, choices, value));
            Ok((*key, value.unwrap_or_else(|| choices[0].to_owned())))
        })
        .collect()
}

/// What background work has to keep to.
pub fn limits(connection: &Connection) -> Result<Limits> {
    Ok(Limits {
        mode: Mode::parse(&read(connection, MODE)?.unwrap_or_default()),
        eco_on_battery: is_on(connection, ECO_ON_BATTERY)?,
        #[cfg(windows)]
        pause_full_screen: is_on(connection, PAUSE_FULL_SCREEN)?,
        #[cfg(not(windows))]
        pause_full_screen: false,
        quiet: read(connection, QUIET_HOURS)?.and_then(|value| quiet_hours(&value)),
    })
}

/// The most memory in bytes for each program that reads documents, if the person chose a limit.
pub fn memory_limit(connection: &Connection) -> Result<Option<u64>> {
    Ok(read(connection, MEMORY)?
        .filter(|value| is_valid(MEMORY, value))
        .and_then(|value| value.parse::<u64>().ok())
        .map(|megabytes| megabytes << 20))
}

/// The languages for scanned pages, the most likely first. Empty when those are not read.
pub fn scan_languages(connection: &Connection) -> Result<Vec<String>> {
    Ok(read(connection, SCANS)?
        .filter(|value| value != "off" && is_valid(SCANS, value))
        .map(|value| value.split('+').map(str::to_owned).collect())
        .unwrap_or_default())
}

/// The languages for text in photos. Empty when photos are not read.
pub fn photo_languages(connection: &Connection) -> Result<Vec<String>> {
    if is_on(connection, PHOTOS)? {
        scan_languages(connection)
    } else {
        Ok(Vec::new())
    }
}

/// For the on or off settings named above.
pub fn is_on(connection: &Connection, key: &str) -> Result<bool> {
    let usual = SETTINGS
        .iter()
        .any(|(known, choices)| *known == key && choices[0] == "on");
    Ok(match read(connection, key)?.as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => usual,
    })
}

pub fn set(connection: &Connection, key: &str, value: &str) -> Result<()> {
    let (key, choices) = SETTINGS
        .iter()
        .find(|(known, _)| *known == key)
        .ok_or_else(|| Error::invalid("There is no setting with that name."))?;
    if !allows(key, choices, value) {
        return Err(Error::invalid("That is not a choice for this setting."));
    }
    if *key == REMEMBER_WINDOW && value == "off" {
        connection.execute("DELETE FROM app_settings WHERE key = ?1", [WINDOW_PLACE])?;
    }
    write(connection, key, value)
}

/// Puts back a setting read from a damaged index. Anything that is not a valid choice is dropped.
pub fn restore(connection: &Connection, key: &str, value: &str) -> Result<()> {
    if is_valid(key, value) {
        write(connection, key, value)?;
    }
    Ok(())
}

pub fn window_place(connection: &Connection) -> Result<Option<WindowPlace>> {
    if !is_on(connection, REMEMBER_WINDOW)? {
        return Ok(None);
    }
    Ok(read(connection, WINDOW_PLACE)?.and_then(|text| {
        let numbers: Vec<i32> = text
            .split(' ')
            .map_while(|part| part.parse().ok())
            .collect();
        let [x, y, width, height, maximized] = numbers[..] else {
            return None;
        };
        Some(WindowPlace {
            x,
            y,
            width: u32::try_from(width).ok()?,
            height: u32::try_from(height).ok()?,
            maximized: maximized != 0,
        })
    }))
}

pub fn set_window_place(connection: &Connection, place: &WindowPlace) -> Result<()> {
    if !is_on(connection, REMEMBER_WINDOW)? {
        return Ok(());
    }
    let WindowPlace {
        x,
        y,
        width,
        height,
        maximized,
    } = place;
    let text = format!("{x} {y} {width} {height} {}", u8::from(*maximized));
    write(connection, WINDOW_PLACE, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_shortcuts_without_a_clash_are_kept() {
        for good in [
            "none",
            "search:ctrl+j",
            "search:ctrl+: pause:ctrl++ reveal:ctrl+shift+enter",
        ] {
            assert!(is_valid(SHORTCUTS, good), "{good}");
        }
        for bad in [
            "",
            "search",
            "search:j",
            "search:ctrl+",
            "search:ctrl+shift+",
            "search:alt+j",
            "search:ctrl+tab",
            "search:ctrl+j  pause:ctrl+p",
            "search:ctrl+j search:ctrl+l",
            "search:ctrl+j pause:ctrl+j",
            "Search:ctrl+j",
        ] {
            assert!(!is_valid(SHORTCUTS, bad), "{bad}");
        }
        assert!(is_choice(SHORTCUTS) && !is_weaker(SHORTCUTS, "search:ctrl+j"));
    }
}
