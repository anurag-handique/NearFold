//! Every setting that works in this version, with its choices. The first choice is the default.
//! Listed in docs/SETTINGS.md. Most are only remembered here for the interface; the constants below
//! name the ones that this crate applies itself.

use crate::error::{Error, Result};
use crate::scanner::{Limits, Mode};
use crate::types::{SavedChoices, WindowPlace};
use neofile_schedule::{Config, Frequency};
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
/// Whether the assistant may propose moving and renaming files.
const SUGGEST_CHANGES: &str = "assistant.suggestChanges";
/// The person's own words about how answers should sound.
const PREFERENCES: &str = "assistant.preferences";
const MOST_PREFERENCES: usize = 2000;
/// Whether requests can be spoken. Only the app applies it and the next two.
const VOICE: &str = "voice.on";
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
/// "off", "hours:6", "day:09:00", or "week:0:09:00" with Monday as 0.
const SCHEDULE: &str = "scan.schedule";
/// Minutes without anyone at the PC. Linux has no common way to ask, so there it is not a setting.
#[cfg(windows)]
const SCHEDULE_IDLE: &str = "scan.scheduleIdle";
const SCHEDULE_BATTERY: &str = "scan.scheduleBattery";
/// Whether it is remembered which files were opened from Neofile.
pub const REMEMBER_OPENED: &str = "privacy.rememberOpened";
/// Whether it is remembered where files were before they moved or went away.
pub const REMEMBER_MOVED: &str = "privacy.rememberMoved";
/// Whether GitHub is asked for a newer version each time the app starts.
const UPDATE_CHECK: &str = "privacy.updateCheck";
pub const NOTIFY_DONE: &str = "notify.scanDone";
pub const NOTIFY_PROBLEMS: &str = "notify.problems";
pub const NOTIFY_NAMES: &str = "notify.showNames";
pub const NOTIFY_SOUND: &str = "notify.sound";
/// "off", or a start and an end such as "22:00-07:00".
const NOTIFY_QUIET: &str = "notify.quiet";
/// Percent, or "off".
const PAUSE_BATTERY: &str = "performance.pauseBattery";
/// The most threads for scanning and looking for copies, or "auto".
const CORES: &str = "performance.cores";
/// Whether the lists of opened files and of searches are emptied when the app closes.
const CLEAR_ON_CLOSE: &str = "privacy.clearOnClose";
/// Whether what was searched for is remembered, and what that was: a JSON list of texts.
const SEARCH_HISTORY: &str = "search.history";
const RECENT_SEARCHES: &str = "search.recentList";
/// Whether the filters of the last search are used again, and which those were: JSON, without the text.
const KEEP_FILTERS: &str = "search.keepFilters";
const LAST_FILTERS: &str = "search.lastFilters";
/// Whether the order is remembered for each approved folder, and those, such as "3:size:down".
const SORT_BY_FOLDER: &str = "files.sortByFolder";
const FOLDER_SORTS: &str = "files.folderSorts";
/// Columns and the right-click menu, in an order as above.
const COLUMNS: &str = "files.columns";
const FILE_MENU: &str = "files.menu";
/// "auto", or widths such as "folder:300 size:90", in pixels at a text size of 100%.
const COLUMN_WIDTHS: &str = "files.columnWidths";
/// Whether several searches can be open, and which were: a JSON list.
const TABS: &str = "files.tabs";
const OPEN_TABS: &str = "files.openTabs";
const MOST_TABS: usize = 12;
/// Questions the person keeps to ask again: a JSON list of texts.
const SAVED_QUESTIONS: &str = "assistant.savedQuestions";
/// How often a copy of the settings is written by itself.
pub const BACKUP: &str = "general.backup";
pub const REMEMBER_WINDOW: &str = "general.rememberWindow";
/// Holds the name of a screen, which only the interface knows.
const LAST_SCREEN: &str = "general.lastScreen";
/// Shortcuts that were changed, such as "search:ctrl+j details:ctrl+shift+d".
const SHORTCUTS: &str = "shortcuts.keys";
const WELCOME_DONE: &str = "general.welcomeDone";
/// The note about AI on the Overview was closed.
const ASK_HINT_DONE: &str = "general.askHintDone";
/// The details of a file are unfolded beside its text.
const FILE_DETAILS: &str = "general.fileDetails";
/// How wide the person made the navigation and the details pane: pixels at a text size of 100%, or "auto".
const RAIL_WIDTH: &str = "appearance.railWidth";
const DETAILS_WIDTH: &str = "appearance.detailsWidth";
/// Not a setting: never listed, and `set` refuses it.
const WINDOW_PLACE: &str = "window.place";

const THEME: &str = "appearance.theme";
/// The themes that "system" and "times" use by day and by night.
const DAY_THEME: &str = "appearance.dayTheme";
const NIGHT_THEME: &str = "appearance.nightTheme";
/// A start and an end of the day such as "07:00-19:00", for "times".
const DAY_HOURS: &str = "appearance.dayHours";
/// "none", or "light" or "dark" and five colours: window, panels, text, borders and selection.
const CUSTOM_THEME: &str = "appearance.customTheme";
/// A ready colour, or any colour such as "#3366cc".
const ACCENT: &str = "appearance.accent";

/// "system", or the name of a font. Only the interface knows whether this PC has it.
const FONT: &str = "appearance.font";
const CODE_FONT: &str = "appearance.codeFont";
/// "usual", or an order such as "files overview -storage", where "-" hides something.
const RAIL_ITEMS: &str = "appearance.railItems";
const TOOLBAR: &str = "appearance.toolbar";
const OVERVIEW_PARTS: &str = "appearance.overviewParts";
/// Colours and icons of approved folders by their number, such as "3:plum:star". They mean nothing on another PC.
const FOLDER_LOOKS: &str = "appearance.folderLooks";

/// The default by day comes first here, and the default by night first below.
const THEMES: [&str; 13] = [
    "light",
    "paper",
    "sand",
    "snow",
    "dark",
    "midnight",
    "slate",
    "forest",
    "plum",
    "ember",
    "contrast-light",
    "contrast-dark",
    "custom",
];
const NIGHT_THEMES: &[&str] = &[
    "dark",
    "midnight",
    "slate",
    "forest",
    "plum",
    "ember",
    "contrast-dark",
    "light",
    "paper",
    "sand",
    "snow",
    "contrast-light",
    "custom",
];
const THEMES_AND_WAYS: &[&str] = &[
    "system",
    "times",
    "light",
    "paper",
    "sand",
    "snow",
    "dark",
    "midnight",
    "slate",
    "forest",
    "plum",
    "ember",
    "contrast-light",
    "contrast-dark",
    "custom",
];

/// A name of a device as the system says it, or "system".
const MICROPHONE: &str = "voice.microphone";
const SPEAKER: &str = "voice.speaker";
/// How many days questions and answers are kept. Only the app applies it.
const HISTORY: &str = "assistant.history";

/// "none", or JSON with a name for each set of settings, such as {"Night":{"appearance.theme":"dark"}}.
const PROFILES: &str = "general.profiles";
const MOST_PROFILES: usize = 12;
const LONGEST_PROFILE_NAME: usize = 40;

/// Switches, the value with which each keeps something, and what that is.
const KEPT: [(&str, &str, &str); 4] = [
    (SEARCH_HISTORY, "on", RECENT_SEARCHES),
    (KEEP_FILTERS, "on", LAST_FILTERS),
    (SORT_BY_FOLDER, "on", FOLDER_SORTS),
    (TABS, "keep", OPEN_TABS),
];

const ON: &[&str] = &["on", "off"];
const OFF: &[&str] = &["off", "on"];
const SETTINGS: &[(&str, &[&str])] = &[
    ("general.startScreen", &["overview", "files", "last"]),
    (REMEMBER_WINDOW, ON),
    // Linux has no one way for these, so there they are not settings.
    #[cfg(windows)]
    ("general.autostart", OFF),
    #[cfg(windows)]
    ("general.keepRunning", OFF),
    #[cfg(windows)]
    (
        "general.openKeys",
        &[
            "off",
            "ctrl+alt+space",
            "ctrl+shift+space",
            "ctrl+alt+n",
            "alt+shift+f",
        ],
    ),
    ("general.clicks", &["double", "single"]),
    ("general.doubleClick", &["open", "reveal"]),
    ("general.showExtensions", ON),
    ("general.formats", &["system", "fixed", "dmy", "mdy", "ymd"]),
    ("general.clock", &["system", "24", "12"]),
    ("general.sizeUnits", &["windows", "decimal", "binary"]),
    (PROFILES, &["none"]),
    (WELCOME_DONE, OFF),
    (ASK_HINT_DONE, OFF),
    (FILE_DETAILS, ON),
    (LAST_SCREEN, &["overview"]),
    (RAIL_WIDTH, &["auto"]),
    (DETAILS_WIDTH, &["auto"]),
    (THEME, THEMES_AND_WAYS),
    (DAY_THEME, &THEMES),
    (NIGHT_THEME, NIGHT_THEMES),
    (DAY_HOURS, &["07:00-19:00"]),
    (CUSTOM_THEME, &["none"]),
    (
        ACCENT,
        &[
            "blue", "pine", "clay", "graphite", "plum", "berry", "teal", "indigo", "olive", "amber",
        ],
    ),
    ("appearance.density", &["comfortable", "compact", "roomy"]),
    (
        "appearance.textSize",
        &[
            "100", "80", "90", "110", "115", "120", "130", "140", "150", "160",
        ],
    ),
    (FONT, &["system"]),
    (CODE_FONT, &["system"]),
    ("appearance.lineSpacing", &["normal", "tight", "wide"]),
    ("appearance.corners", &["round", "square"]),
    ("appearance.iconSize", &["normal", "large"]),
    ("appearance.scrollBars", &["thin", "wide"]),
    ("appearance.chartColours", &["usual", "soft", "clear"]),
    (
        "appearance.codeColours",
        &["theme", "vivid", "calm", "plain"],
    ),
    ("appearance.railSide", &["left", "right"]),
    ("appearance.detailsPlace", &["side", "bottom"]),
    ("appearance.statusBar", ON),
    (RAIL_ITEMS, &["usual"]),
    (TOOLBAR, &["usual"]),
    (OVERVIEW_PARTS, &["usual"]),
    ("appearance.focus", &["normal", "thick"]),
    ("appearance.bigTargets", OFF),
    ("appearance.underlineLinks", OFF),
    (FOLDER_LOOKS, &["none"]),
    ("code.lineNumbers", ON),
    ("code.wrap", &["auto", "on", "off"]),
    ("code.tabWidth", &["4", "2", "8"]),
    ("appearance.detailsPane", ON),
    ("appearance.sidebar", &["names", "icons"]),
    ("appearance.reduceMotion", &["system", "on"]),
    ("files.view", &["list", "compact", "grid"]),
    ("files.pictureSize", &["medium", "small", "large"]),
    (COLUMNS, &["usual"]),
    (COLUMN_WIDTHS, &["auto"]),
    ("files.group", &["none", "type", "date", "folder"]),
    (SORT_BY_FOLDER, OFF),
    (FOLDER_SORTS, &["none"]),
    (TABS, &["off", "on", "keep"]),
    (OPEN_TABS, &["none"]),
    ("files.split", OFF),
    (FILE_MENU, &["usual"]),
    ("preview.text", &["auto", "ask"]),
    ("preview.pictures", ON),
    ("preview.textSize", &["100", "90", "115", "130", "150"]),
    ("preview.most", &["any", "1", "10", "50"]),
    ("search.sort", &["relevance", "name", "size", "modified"]),
    ("search.instant", &["typing", "enter"]),
    ("search.matchCase", OFF),
    ("search.wholeWords", OFF),
    ("search.pageSize", &["100", "50", "200", "500"]),
    (KEEP_FILTERS, OFF),
    (LAST_FILTERS, &["none"]),
    (SEARCH_HISTORY, OFF),
    (RECENT_SEARCHES, &["none"]),
    (INCLUDE_OFFLINE, ON),
    (CONTENTS, ON),
    (MEANING, OFF),
    (ASSISTANT, OFF),
    ("assistant.model", &["fast", "careful"]),
    ("assistant.style", &["short", "normal", "detailed"]),
    (PREFERENCES, &[""]),
    ("assistant.unload", &["15", "5", "30", "60", "never"]),
    (HISTORY, &["off", "7", "30", "90"]),
    ("assistant.sources", &["5", "3", "2"]),
    (SAVED_QUESTIONS, &["none"]),
    (SUGGEST_CHANGES, &["never", "ask"]),
    (VOICE, OFF),
    (MICROPHONE, &["system"]),
    (SPEAKER, &["system"]),
    (
        "voice.talkKeys",
        &["ctrl+space", "ctrl+shift+space", "f8", "f9"],
    ),
    ("voice.language", &["en", "hi"]),
    ("voice.read", OFF),
    ("scan.onOpen", ON),
    (SCANS, &["off", "eng", "eng+hin"]),
    (PHOTOS, OFF),
    (SKIP_SYSTEM, ON),
    (SKIP_HIDDEN, ON),
    (SCHEDULE, &["off"]),
    #[cfg(windows)]
    (SCHEDULE_IDLE, &["off", "5", "15", "30", "60"]),
    (SCHEDULE_BATTERY, OFF),
    (REDACT_LOGS, ON),
    (REMEMBER_OPENED, ON),
    (REMEMBER_MOVED, ON),
    (CLEAR_ON_CLOSE, OFF),
    ("privacy.blurAway", OFF),
    #[cfg(windows)]
    ("privacy.lockWithWindows", OFF),
    (UPDATE_CHECK, OFF),
    (BACKUP, &["off", "day", "week"]),
    (MODE, &["balanced", "eco", "performance"]),
    (ECO_ON_BATTERY, ON),
    #[cfg(windows)]
    (PAUSE_FULL_SCREEN, ON),
    (QUIET_HOURS, &["off"]),
    (PAUSE_BATTERY, &["off", "10", "20", "30", "50"]),
    (CORES, &["auto", "1", "2", "4", "6"]),
    (
        "performance.indexLimit",
        &["off", "500", "1000", "2000", "5000"],
    ),
    (MEMORY, &["auto", "1024", "512", "256"]),
    (NOTIFY_DONE, OFF),
    (NOTIFY_PROBLEMS, ON),
    (NOTIFY_NAMES, OFF),
    (NOTIFY_SOUND, ON),
    (NOTIFY_QUIET, &["off"]),
    (SHORTCUTS, &["none"]),
];

/// Something the person chooses, unlike what the app only remembers for itself.
pub fn is_choice(key: &str) -> bool {
    ![
        LAST_SCREEN,
        WELCOME_DONE,
        ASK_HINT_DONE,
        FILE_DETAILS,
        RAIL_WIDTH,
        DETAILS_WIDTH,
        FOLDER_LOOKS,
        COLUMN_WIDTHS,
        FOLDER_SORTS,
        LAST_FILTERS,
        OPEN_TABS,
        RECENT_SEARCHES,
        SAVED_QUESTIONS,
    ]
    .contains(&key)
        && SETTINGS.iter().any(|(known, _)| *known == key)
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
        || [
            NOTIFY_NAMES,
            CONTENTS,
            MEANING,
            ASSISTANT,
            VOICE,
            PHOTOS,
            REMEMBER_OPENED,
            REMEMBER_MOVED,
            UPDATE_CHECK,
            SEARCH_HISTORY,
            KEEP_FILTERS,
        ]
        .contains(&key)
            && value == "on"
        || [SCANS, HISTORY].contains(&key) && value != "off"
        || key == SUGGEST_CHANGES && value == "ask"
        || key == TABS && value == "keep"
}

/// Puts every choice back to its default. What the app remembers for itself stays.
pub fn reset(connection: &Connection) -> Result<()> {
    let choices = SETTINGS
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| is_choice(key));
    for key in choices.chain(KEPT.map(|(_, _, kept)| kept)) {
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
        || key == PREFERENCES && value.chars().count() <= MOST_PREFERENCES
        || [QUIET_HOURS, NOTIFY_QUIET].contains(&key) && quiet_hours(value).is_some()
        || key == SCHEDULE && frequency(value).is_some()
        || [MICROPHONE, SPEAKER].contains(&key) && is_device(value)
        || key == DAY_HOURS && quiet_hours(value).is_some()
        || key == ACCENT && is_colour(value)
        || key == CUSTOM_THEME && is_theme(value)
        || [FONT, CODE_FONT].contains(&key) && is_font(value)
        || [RAIL_ITEMS, TOOLBAR, OVERVIEW_PARTS, COLUMNS, FILE_MENU].contains(&key)
            && is_order(value)
        || key == PROFILES && are_profiles(value)
        || key == FOLDER_LOOKS && are_looks(value)
        || key == COLUMN_WIDTHS && are_widths(value)
        || key == FOLDER_SORTS && are_sorts(value)
        || key == LAST_FILTERS && serde_json::from_str(value).is_ok_and(|one| is_search(&one))
        || key == OPEN_TABS
            && serde_json::from_str::<Vec<SavedChoices>>(value).is_ok_and(|tabs| {
                (1..=MOST_TABS).contains(&tabs.len()) && tabs.iter().all(is_search)
            })
        || key == RECENT_SEARCHES && are_texts(value, 20, 256)
        || key == SAVED_QUESTIONS && are_texts(value, 50, 1000)
        || [RAIL_WIDTH, DETAILS_WIDTH].contains(&key) && is_width(value)
}

fn is_device(value: &str) -> bool {
    (1..=200).contains(&value.chars().count()) && !value.contains(char::is_control)
}

/// "#" and six digits in lower case, as the system's colour picker writes it.
fn is_colour(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|digits| {
        digits.len() == 6
            && digits
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn is_theme(value: &str) -> bool {
    let mut parts = value.split(' ');
    matches!(parts.next(), Some("light" | "dark"))
        && parts.clone().count() == 5
        && parts.all(is_colour)
}

/// Letters, digits and a few signs. Nothing that could end the name inside a style.
fn is_font(value: &str) -> bool {
    value.chars().count() <= 64
        && value.starts_with(char::is_alphanumeric)
        && !value.ends_with(' ')
        && value
            .chars()
            .all(|letter| letter.is_alphanumeric() || " ._-".contains(letter))
}

/// Short names, none of them twice. The interface leaves out names it does not know.
fn is_order(value: &str) -> bool {
    let mut names = BTreeSet::new();
    value.split(' ').all(|part| {
        let name = part.strip_prefix('-').unwrap_or(part);
        (1..=24).contains(&name.len())
            && name.bytes().all(|letter| letter.is_ascii_lowercase())
            && names.insert(name)
    }) && names.len() <= 24
}

fn are_looks(value: &str) -> bool {
    let mut folders = BTreeSet::new();
    value.len() <= 20_000
        && value.split(' ').all(|part| {
            let word = |text: &str| {
                (1..=12).contains(&text.len())
                    && text.bytes().all(|letter| letter.is_ascii_lowercase())
            };
            match part.split(':').collect::<Vec<_>>()[..] {
                [folder, colour, icon] => {
                    folder
                        .parse::<u32>()
                        .is_ok_and(|number| number.to_string() == folder)
                        && word(colour)
                        && word(icon)
                        && folders.insert(folder)
                }
                _ => false,
            }
        })
}

/// A profile holds only how the app looks and behaves, so that switching one never loosens anything that protects.
fn in_profile(key: &str) -> bool {
    let named = ["appearance.", "code.", "performance.", "preview."]
        .iter()
        .any(|part| key.starts_with(part));
    is_choice(key)
        && (named
            || [
                "files.view",
                "files.pictureSize",
                COLUMNS,
                "files.group",
                "search.sort",
                NOTIFY_DONE,
                NOTIFY_PROBLEMS,
            ]
            .contains(&key))
}

fn are_profiles(value: &str) -> bool {
    type Profiles = BTreeMap<String, BTreeMap<String, String>>;
    if value.len() > 60_000 {
        return false;
    }
    let Ok(profiles) = serde_json::from_str::<Profiles>(value) else {
        return false;
    };
    (1..=MOST_PROFILES).contains(&profiles.len())
        && profiles.iter().all(|(name, chosen)| {
            (1..=LONGEST_PROFILE_NAME).contains(&name.chars().count())
                && !name.contains(char::is_control)
                // A setting of another version or system is left out by the interface.
                && chosen.iter().all(|(key, value)| {
                    !SETTINGS.iter().any(|(known, _)| known == key)
                        || in_profile(key) && is_valid(key, value)
                })
        })
}

fn is_search(search: &SavedChoices) -> bool {
    crate::saved::check(search).is_ok()
}

/// A JSON list of different texts, none of them empty.
fn are_texts(value: &str, most: usize, longest: usize) -> bool {
    let Ok(texts) = serde_json::from_str::<Vec<String>>(value) else {
        return false;
    };
    let mut known = BTreeSet::new();
    (1..=most).contains(&texts.len())
        && texts.iter().all(|text| {
            text.trim() == text
                && (1..=longest).contains(&text.chars().count())
                && !text.contains(char::is_control)
                && known.insert(text)
        })
}

fn are_widths(value: &str) -> bool {
    let mut columns = BTreeSet::new();
    value.split(' ').all(|part| {
        part.split_once(':').is_some_and(|(column, width)| {
            ["folder", "type", "size", "modified"].contains(&column)
                && is_width(width)
                && columns.insert(column)
        })
    })
}

fn are_sorts(value: &str) -> bool {
    let mut folders = BTreeSet::new();
    value.len() <= 10_000
        && value
            .split(' ')
            .all(|part| match part.split(':').collect::<Vec<_>>()[..] {
                [folder, sort, way] => {
                    folder
                        .parse::<u32>()
                        .is_ok_and(|number| number.to_string() == folder)
                        && ["relevance", "name", "size", "modified"].contains(&sort)
                        && ["up", "down"].contains(&way)
                        && folders.insert(folder)
                }
                _ => false,
            })
}

fn is_width(value: &str) -> bool {
    value
        .parse::<u16>()
        .is_ok_and(|width| (40..=4000).contains(&width) && width.to_string() == value)
}

/// Minutes since midnight, from a time such as "09:00".
fn time_of_day(text: &str) -> Option<u16> {
    let (hour, minute) = text.split_once(':')?;
    let two = |part: &str, most: u16| -> Option<u16> {
        let plain = part.len() == 2 && part.bytes().all(|digit| digit.is_ascii_digit());
        let number = part.parse().ok().filter(|number| *number <= most);
        number.filter(|_| plain)
    };
    Some(two(hour, 23)? * 60 + two(minute, 59)?)
}

fn frequency(value: &str) -> Option<Frequency> {
    let (kind, rest) = value.split_once(':').unwrap_or((value, ""));
    let frequency = match kind {
        "off" if value == "off" => Frequency::Off,
        "hours" => {
            let hours = rest.parse::<u16>().ok()?;
            if hours.to_string() != rest {
                return None;
            }
            Frequency::Hours { hours }
        }
        "day" => Frequency::Day {
            minute: time_of_day(rest)?,
        },
        "week" => {
            let (day, time) = rest.split_once(':')?;
            Frequency::Week {
                weekday: ["0", "1", "2", "3", "4", "5", "6"]
                    .iter()
                    .position(|one| *one == day)? as u8,
                minute: time_of_day(time)?,
            }
        }
        _ => return None,
    };
    let config = Config {
        frequency,
        ..Config::default()
    };
    config.is_valid().then_some(frequency)
}

/// When scans start by themselves.
pub fn schedule(connection: &Connection) -> Result<Config> {
    let frequency = read(connection, SCHEDULE)?.and_then(|value| frequency(&value));
    #[cfg(windows)]
    let idle_minutes = read(connection, SCHEDULE_IDLE)?.and_then(|value| value.parse().ok());
    #[cfg(not(windows))]
    let idle_minutes = None;
    Ok(Config {
        frequency: frequency.unwrap_or_default(),
        idle_minutes,
        on_battery: is_on(connection, SCHEDULE_BATTERY)?,
    })
}

/// Two different times of the day, in minutes since midnight.
fn quiet_hours(value: &str) -> Option<(u16, u16)> {
    let (start, end) = value.split_once('-')?;
    Some((time_of_day(start)?, time_of_day(end)?)).filter(|(start, end)| start != end)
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
                && action.bytes().all(|letter| letter.is_ascii_alphabetic())
                && action.starts_with(|letter: char| letter.is_ascii_lowercase())
                && key.is_some_and(|key| {
                    key == "enter" || key.chars().count() == 1 && !key.contains(char::is_control)
                })
                && actions.insert(action)
                && taken.insert(keys)
        })
}

pub fn read(connection: &Connection, key: &str) -> Result<Option<String>> {
    Ok(connection
        .prepare_cached("SELECT value FROM app_settings WHERE key = ?1")?
        .query_row([key], |row| row.get(0))
        .optional()?)
}

pub fn write(connection: &Connection, key: &str, value: &str) -> Result<()> {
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
        low_battery: read(connection, PAUSE_BATTERY)?
            .filter(|value| is_valid(PAUSE_BATTERY, value))
            .and_then(|value| value.parse().ok()),
        cores: read(connection, CORES)?
            .filter(|value| is_valid(CORES, value))
            .and_then(|value| value.parse().ok()),
    })
}

/// Whether the person wants no notifications at this time of the day.
pub fn no_notices_now(connection: &Connection) -> Result<bool> {
    let Some((start, end)) = read(connection, NOTIFY_QUIET)?.and_then(|value| quiet_hours(&value))
    else {
        return Ok(false);
    };
    let [.., hour, minute] = crate::search::local_now(connection)?;
    let now = u16::try_from(hour * 60 + minute).unwrap_or(0);
    Ok(if start < end {
        (start..end).contains(&now)
    } else {
        now >= start || now < end
    })
}

/// Empties the lists of opened files and of searches, if the person wants that whenever the app closes.
pub fn clear_if_wanted(connection: &Connection) -> Result<()> {
    if is_on(connection, CLEAR_ON_CLOSE)? {
        crate::recent::forget_opened(connection)?;
        for key in [RECENT_SEARCHES, LAST_FILTERS, OPEN_TABS] {
            connection.execute("DELETE FROM app_settings WHERE key = ?1", [key])?;
        }
    }
    Ok(())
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
    // Switched off means that nothing is kept.
    for (switch, keeps, kept) in KEPT {
        if *key == switch && value != keeps {
            connection.execute("DELETE FROM app_settings WHERE key = ?1", [kept])?;
        }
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
    fn a_schedule_is_only_kept_when_it_makes_sense() {
        for good in ["off", "hours:1", "hours:720", "day:09:00", "week:6:23:59"] {
            assert!(is_valid(SCHEDULE, good), "{good}");
        }
        for bad in [
            "",
            "off:",
            "hours:0",
            "hours:721",
            "hours:06",
            "hours:-1",
            "day",
            "day:24:00",
            "day:9:00",
            "week:7:09:00",
            "week:09:00",
            "month:1",
        ] {
            assert!(!is_valid(SCHEDULE, bad), "{bad}");
        }
        assert!(is_weaker(REMEMBER_OPENED, "on") && !is_weaker(REMEMBER_MOVED, "off"));
    }

    #[test]
    fn themes_and_colours_are_only_kept_when_they_are_whole() {
        let own = "dark #101214 #1b1e22 #e8eaed #30353b #24405c";
        for (key, good) in [
            (THEME, "times"),
            (THEME, "midnight"),
            (THEME, "custom"),
            (NIGHT_THEME, "paper"),
            (DAY_HOURS, "22:00-06:00"),
            (ACCENT, "olive"),
            (
                PROFILES,
                r##"{"Night":{"appearance.theme":"dark"},"काम":{"notify.scanDone":"on"}}"##,
            ),
            (ACCENT, "#3366cc"),
            (CUSTOM_THEME, "none"),
            (CUSTOM_THEME, own),
            (FONT, "Segoe UI Variable Text"),
            (RAIL_ITEMS, "files overview -storage"),
            (FOLDER_LOOKS, "3:plum:star 12:clay:folder"),
        ] {
            assert!(is_valid(key, good), "{key} {good}");
        }
        for (key, bad) in [
            (THEME, "purple"),
            (FONT, "Arial\"; x"),
            (FONT, ""),
            (FONT, "Arial "),
            (RAIL_ITEMS, "files files"),
            (RAIL_ITEMS, "files  storage"),
            (RAIL_ITEMS, "--files"),
            (FOLDER_LOOKS, "3:plum"),
            (FOLDER_LOOKS, "03:plum:star"),
            (FOLDER_LOOKS, "3:plum:star 3:clay:star"),
            (DAY_THEME, "system"),
            (DAY_HOURS, "7:00-19:00"),
            (ACCENT, "#3366CC"),
            (ACCENT, "#36c"),
            (PROFILES, "{}"),
            (PROFILES, r#"{"":{}}"#),
            (PROFILES, r#"{"A":{"appearance.theme":"purple"}}"#),
            (PROFILES, r#"{"A":{"privacy.redactLogs":"on"}}"#),
            (PROFILES, r#"{"A":{"general.profiles":"none"}}"#),
            (ACCENT, "red;"),
            (CUSTOM_THEME, "dark #101214"),
            (CUSTOM_THEME, "blue #101214 #1b1e22 #e8eaed #30353b #24405c"),
            (CUSTOM_THEME, &format!("{own} #000000")),
            (CUSTOM_THEME, &own.replace(' ', "  ")),
        ] {
            assert!(!is_valid(key, bad), "{key} {bad}");
        }
    }

    #[test]
    fn what_is_remembered_is_only_kept_when_it_is_whole() {
        let search = |text: &str, kind: &str| {
            format!(
                r#"{{"text":"{text}","inside":false,"meaning":false,"type":{kind},"minSize":null,"maxSize":null,"period":null,"modifiedAfterMs":null,"modifiedBeforeMs":null,"rootId":3,"sort":"size","descending":true}}"#
            )
        };
        let good = search("lease", "\"pdf\"");
        for (key, value) in [
            (MICROPHONE, "Headset (USB) काम"),
            (HISTORY, "30"),
            (COLUMNS, "folder type -size modified"),
            (COLUMN_WIDTHS, "folder:300 size:90"),
            (FOLDER_SORTS, "3:size:down 12:name:up"),
            (LAST_FILTERS, good.as_str()),
            (OPEN_TABS, &format!("[{good},{good}]")),
            (RECENT_SEARCHES, r#"["lease","काम"]"#),
            (SAVED_QUESTIONS, r#"["When does the lease end?"]"#),
            (NOTIFY_QUIET, "22:00-07:00"),
        ] {
            assert!(is_valid(key, value), "{key} {value}");
        }
        for (key, value) in [
            (MICROPHONE, ""),
            (SPEAKER, "a\nb"),
            (HISTORY, "8"),
            (COLUMN_WIDTHS, "name:300"),
            (COLUMN_WIDTHS, "size:90 size:80"),
            (FOLDER_SORTS, "3:size"),
            (FOLDER_SORTS, "3:size:down 3:name:up"),
            (LAST_FILTERS, "{}x"),
            (LAST_FILTERS, &search("lease", "\"../\"")),
            (OPEN_TABS, "[]"),
            (RECENT_SEARCHES, r#"["lease","lease"]"#),
            (RECENT_SEARCHES, r#"[""]"#),
            (NOTIFY_QUIET, "22:00-22:00"),
        ] {
            assert!(!is_valid(key, value), "{key} {value}");
        }
        for key in [LAST_FILTERS, OPEN_TABS, RECENT_SEARCHES, SAVED_QUESTIONS] {
            assert!(!is_choice(key), "{key} would be exported");
        }
        assert!(is_weaker(SEARCH_HISTORY, "on") && is_weaker(TABS, "keep"));
        assert!(!is_weaker(TABS, "on"));
    }

    #[test]
    fn only_well_formed_shortcuts_without_a_clash_are_kept() {
        for good in [
            "none",
            "search:ctrl+j",
            "usualSize:ctrl+9 newTab:ctrl+t",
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
