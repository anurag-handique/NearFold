//! Rules in plain English, and what in a rule the person did not ask for.

use crate::{Action, Condition, Folder, Root, Rule, When};

/// The rule as a sentence. Made from the rule itself, never from what a model says about it.
pub fn describe(rule: &Rule, roots: &[Root]) -> String {
    let mut text = String::from(match rule.when {
        When::New => "When a new file appears in ",
        When::NewOrChanged => "When a file is new or changes in ",
    });
    text.push_str(&place(&rule.folder, roots));
    if rule.below {
        text.push_str(" or a folder below it");
    }
    for condition in &rule.conditions {
        text.push_str(", and ");
        text.push_str(&match condition {
            Condition::Type(types) => {
                let types: Vec<String> = types.iter().map(|one| one.to_uppercase()).collect();
                format!("its type is {}", types.join(" or "))
            }
            Condition::NameContains(words) => format!("its name contains {}", quoted(words)),
            Condition::TextContains(words) => format!("its text contains {}", quoted(words)),
            Condition::LargerThan(size) => format!("it is larger than {}", size_text(*size)),
            Condition::SmallerThan(size) => format!("it is smaller than {}", size_text(*size)),
        });
    }
    text.push_str(&match &rule.then {
        Action::SuggestMove(to) => format!(": suggest moving it to {}.", place(to, roots)),
        Action::SuggestRename(name) => {
            format!(": suggest the new name \"{name}\", with the same type.")
        }
        Action::Tell => ": tell me.".to_owned(),
    });
    text
}

fn place(folder: &Folder, roots: &[Root]) -> String {
    let root = roots
        .iter()
        .find(|root| root.id == folder.root)
        .map_or("a folder that is no longer approved", |root| &root.name);
    if folder.path.is_empty() {
        return root.to_owned();
    }
    let separator = if cfg!(windows) { "\\" } else { "/" };
    format!("{root}{separator}{}", folder.path.replace('/', separator))
}

fn quoted(words: &[String]) -> String {
    let words: Vec<String> = words.iter().map(|word| format!("\"{word}\"")).collect();
    words.join(" or ")
}

/// Exact, because the rule is. "5 MB" only when it is exactly that.
fn size_text(size: u64) -> String {
    [(1 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")]
        .into_iter()
        .find(|(unit, _)| size >= *unit && size.is_multiple_of(*unit))
        .map_or_else(
            || format!("{size} bytes"),
            |(unit, name)| format!("{} {name}", size / unit),
        )
}

/// Something in a model's rule that the person's own words do not show. Mark it for the person to check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doubt {
    /// A file type, word, size or folder that the request does not mention.
    NotMentioned(String),
    /// The request has a word such as "except", which no rule can express.
    Exception(String),
    /// The request asks for something that no rule does, such as "delete".
    CannotDo(String),
    /// The request speaks of a time, such as "every Friday". Rules only react to files.
    Schedule(String),
}

const EXCEPTIONS: &[&str] = &[
    "aren't",
    "but",
    "doesn't",
    "don't",
    "except",
    "excluding",
    "isn't",
    "never",
    "not",
    "unless",
    "without",
];
const IMPOSSIBLE: &[&str] = &[
    "archive",
    "compress",
    "convert",
    "copy",
    "delete",
    "download",
    "email",
    "encrypt",
    "erase",
    "execute",
    "install",
    "launch",
    "open",
    "overwrite",
    "print",
    "remove",
    "replace",
    "run",
    "send",
    "share",
    "trash",
    "unzip",
    "upload",
    "zip",
];
const TIMES: &[&str] = &[
    "ago",
    "daily",
    "days",
    "every",
    "friday",
    "hourly",
    "monday",
    "monthly",
    "older",
    "saturday",
    "sunday",
    "thursday",
    "today",
    "tomorrow",
    "tuesday",
    "wednesday",
    "weekly",
    "yearly",
];
const GROUPS: &[(&[&str], &[&str])] = &[
    (
        &["picture", "pictures", "photo", "photos", "image", "images"],
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "svg", "raw",
        ],
    ),
    (&["screenshot", "screenshots"], &["png", "jpg", "jpeg"]),
    (
        &["document", "documents"],
        &["pdf", "doc", "docx", "odt", "rtf", "txt", "md"],
    ),
    (&["word"], &["doc", "docx"]),
    (&["excel"], &["xls", "xlsx"]),
    (&["powerpoint"], &["ppt", "pptx"]),
    (
        &["spreadsheet", "spreadsheets"],
        &["xls", "xlsx", "ods", "csv"],
    ),
    (
        &["presentation", "presentations", "slides"],
        &["ppt", "pptx", "odp"],
    ),
    (
        &["video", "videos", "movie", "movies"],
        &["mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v"],
    ),
    (
        &["music", "audio", "song", "songs", "recording", "recordings"],
        &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"],
    ),
    (
        &["archives", "zips"],
        &["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
    ),
    (&["installer", "installers"], &["exe", "msi", "deb", "rpm"]),
];

/// Compares a rule with the person's request. Knows only English words: for another language nearly
/// everything is a doubt. No doubt does not prove that the rule is right.
pub fn doubts(request: &str, rule: &Rule, roots: &[Root]) -> Vec<Doubt> {
    let request = request.to_lowercase().replace('\u{2019}', "'");
    let words: Vec<&str> = request
        .split(|sign: char| !sign.is_alphanumeric() && sign != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    let mut doubts = Vec::new();
    let mut add = |doubt| {
        if !doubts.contains(&doubt) {
            doubts.push(doubt);
        }
    };
    for condition in &rule.conditions {
        match condition {
            Condition::Type(types) => {
                for one in types {
                    let one = one.to_lowercase();
                    let plural = format!("{one}s");
                    let known = words.contains(&one.as_str())
                        || words.contains(&plural.as_str())
                        || GROUPS.iter().any(|(names, types)| {
                            types.contains(&one.as_str())
                                && names.iter().any(|name| words.contains(name))
                        });
                    if !known {
                        add(Doubt::NotMentioned(one));
                    }
                }
            }
            Condition::NameContains(all) | Condition::TextContains(all) => {
                for one in all {
                    if !request.contains(&one.to_lowercase()) {
                        add(Doubt::NotMentioned(one.clone()));
                    }
                }
            }
            Condition::LargerThan(size) | Condition::SmallerThan(size) => {
                if !sizes(&request).contains(size) {
                    add(Doubt::NotMentioned(size_text(*size)));
                }
            }
        }
    }
    let mut folder = |folder: &Folder| {
        let name = match folder.path.split('/').rfind(|part| !part.contains('{')) {
            Some(name) if !name.is_empty() => Some(name),
            _ => roots
                .iter()
                .find(|root| root.id == folder.root)
                .map(|root| root.name.as_str()),
        };
        if !name.is_some_and(|name| request.contains(&name.to_lowercase())) {
            add(Doubt::NotMentioned(place(folder, roots)));
        }
    };
    folder(&rule.folder);
    if let Action::SuggestMove(to) = &rule.then {
        folder(to);
    }
    for word in &words {
        // A word that the rule itself looks for says nothing about what the person wants done.
        let looked_for = rule.conditions.iter().any(|condition| match condition {
            Condition::NameContains(all) | Condition::TextContains(all) => {
                all.iter().any(|one| one.to_lowercase().contains(word))
            }
            Condition::Type(types) => types.iter().any(|one| one.eq_ignore_ascii_case(word)),
            _ => false,
        });
        let doubt = if EXCEPTIONS.contains(word) {
            Doubt::Exception
        } else if looked_for {
            continue;
        } else if IMPOSSIBLE.contains(word) {
            Doubt::CannotDo
        } else if TIMES.contains(word) {
            Doubt::Schedule
        } else {
            continue;
        };
        add(doubt((*word).to_owned()));
    }
    doubts
}

/// Every size in the text, such as "10 MB" or "1.5gb", counted in both usual ways.
fn sizes(text: &str) -> Vec<u64> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(|sign: char| sign.is_ascii_digit()) {
        rest = &rest[start..];
        let end = rest
            .find(|sign: char| !sign.is_ascii_digit() && sign != '.')
            .unwrap_or(rest.len());
        let number = rest[..end].trim_end_matches('.').parse::<f64>();
        rest = &rest[end..];
        let unit: String = rest
            .trim_start()
            .chars()
            .take_while(|sign| sign.is_alphabetic())
            .collect();
        let power = match unit.as_str() {
            "byte" | "bytes" => 0,
            "k" | "kb" | "kib" | "kilobytes" => 1,
            "m" | "mb" | "mib" | "megabyte" | "megabytes" => 2,
            "g" | "gb" | "gib" | "gigabyte" | "gigabytes" => 3,
            _ => continue,
        };
        if let Ok(number) = number {
            for step in [1000_f64, 1024_f64] {
                found.push((number * step.powi(power)).round() as u64);
            }
        }
    }
    found
}
