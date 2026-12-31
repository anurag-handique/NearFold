//! Looks at files and says what the rules would suggest.

use crate::check::{check, is_part};
use crate::{Action, Condition, Folder, Root, Rule, When, is_same_or_below, key, split_name};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// Longer lists cannot be read through. The rest is only counted.
const SHOWN: usize = 1000;

/// Moving these can break what uses them, so only a rule that names the type suggests it.
const PROGRAMS: &[&str] = &[
    "appimage",
    "appref-ms",
    "bat",
    "cmd",
    "com",
    "cpl",
    "deb",
    "desktop",
    "dll",
    "drv",
    "exe",
    "hta",
    "inf",
    "jar",
    "js",
    "jse",
    "lnk",
    "msi",
    "msix",
    "msp",
    "ocx",
    "ps1",
    "psm1",
    "py",
    "reg",
    "rpm",
    "scr",
    "sh",
    "so",
    "sys",
    "url",
    "vbe",
    "vbs",
    "wsf",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    /// It is new in its folder. A file moved there from another folder counts too.
    New,
    Changed,
}

/// A file as the index knows it.
#[derive(Debug, Clone)]
pub struct File {
    pub id: i64,
    pub folder: Folder,
    pub name: String,
    pub size: u64,
    /// Year, month and day of the last change, in the person's time zone.
    pub modified: Option<(i32, u8, u8)>,
    pub cloud_only: bool,
    pub happened: Happened,
}

/// What a rule needs to know beyond the file itself. The app answers from the index and the disk.
pub trait Facts {
    /// `None` when that is not known: the text was not read, or only a part without these words was.
    fn text_contains(&self, file: i64, words: &[String]) -> Option<bool>;
    /// Whether the folder already has something with this name. A folder that does not exist has nothing.
    fn name_taken(&self, folder: &Folder, name: &str) -> bool;
}

/// Only a suggestion. Whoever carries it out after the person's yes checks the file and the place again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// 0 in a preview.
    pub rule: i64,
    pub file: i64,
    pub from: Folder,
    pub name: String,
    pub proposed: Proposed,
    /// Show it, but do not offer it.
    pub blocked: Option<Blocked>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proposed {
    /// `numbered`: the name was taken, so it got a number.
    Move {
        to: Folder,
        name: String,
        numbered: bool,
    },
    Rename {
        name: String,
        numbered: bool,
    },
    Tell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// Its contents are not on this computer.
    CloudOnly,
    /// A program or something like it, and the rule does not name its type.
    Program,
    /// The new place needs a date, and the file has none.
    NoDate,
    /// The new name is too long, or not one that every system accepts.
    BadName,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub proposals: Vec<Proposal>,
    /// All that match, also the ones beyond the end of `proposals`.
    pub matches: usize,
    /// Files that may match, but whose text is not known. Say so; do not count them as "no".
    pub unknown: usize,
    /// Rules that are on but no longer pass the check, for example because their folder was removed.
    pub broken: Vec<i64>,
    pub cancelled: bool,
}

/// What a rule would suggest for files that are already there.
#[derive(Debug, Clone)]
pub struct Preview {
    pub(crate) rule: Rule,
    outcome: Outcome,
}

impl Preview {
    pub fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

/// Runs a rule on files that are already there, as if each were new.
pub fn preview(
    rule: &Rule,
    roots: &[Root],
    files: impl IntoIterator<Item = File>,
    facts: &dyn Facts,
    cancel: &AtomicBool,
) -> Preview {
    let files = files.into_iter().map(|file| File {
        happened: Happened::New,
        ..file
    });
    Preview {
        rule: rule.clone(),
        outcome: run(&[(0, rule)], roots, files, facts, cancel),
    }
}

/// The first rule that suggests a move or a new name for a file wins. Every `Tell` rule counts.
pub(crate) fn run(
    rules: &[(i64, &Rule)],
    roots: &[Root],
    files: impl IntoIterator<Item = File>,
    facts: &dyn Facts,
    cancel: &AtomicBool,
) -> Outcome {
    let mut outcome = Outcome::default();
    let mut usable = Vec::new();
    for &(id, rule) in rules {
        if check(rule, roots).is_empty() {
            usable.push((id, rule));
        } else {
            outcome.broken.push(id);
        }
    }
    // Names that earlier suggestions of this run already use.
    let mut claimed = HashSet::new();
    for file in files {
        if cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        // The lock files of Office.
        if file.name.starts_with("~$") {
            continue;
        }
        let (mut placed, mut unknown) = (false, false);
        for &(id, rule) in &usable {
            if placed && rule.then != Action::Tell {
                continue;
            }
            match matches(rule, &file, facts) {
                Some(false) => continue,
                None => {
                    unknown = true;
                    // This rule might be the one that decides, so a later one must not take its place.
                    placed |= rule.then != Action::Tell;
                    continue;
                }
                Some(true) => {}
            }
            let room = outcome.proposals.len() < SHOWN;
            let Some((proposed, blocked)) = act(rule, &file, facts, &mut claimed, room) else {
                continue;
            };
            placed |= rule.then != Action::Tell;
            outcome.matches += 1;
            if room {
                outcome.proposals.push(Proposal {
                    rule: id,
                    file: file.id,
                    from: file.folder.clone(),
                    name: file.name.clone(),
                    proposed,
                    blocked,
                });
            }
        }
        outcome.unknown += usize::from(unknown);
    }
    outcome
}

/// `None` when it depends on text that is not known.
fn matches(rule: &Rule, file: &File, facts: &dyn Facts) -> Option<bool> {
    let in_place = if rule.below {
        is_same_or_below(&file.folder, &rule.folder)
    } else {
        file.folder.root == rule.folder.root && key(&file.folder.path) == key(&rule.folder.path)
    };
    if !in_place || rule.when == When::New && file.happened != Happened::New {
        return Some(false);
    }
    let (stem, extension) = split_name(&file.name);
    let stem = stem.to_lowercase();
    let quick = rule.conditions.iter().all(|condition| match condition {
        Condition::Type(types) => names_type(types, extension),
        Condition::NameContains(words) => {
            words.iter().any(|word| stem.contains(&word.to_lowercase()))
        }
        Condition::LargerThan(size) => file.size > *size,
        Condition::SmallerThan(size) => file.size < *size,
        Condition::TextContains(_) => true,
    });
    if !quick {
        return Some(false);
    }
    // Last, because it takes the longest. A clear no counts more than something unknown.
    let mut answer = Some(true);
    for condition in &rule.conditions {
        if let Condition::TextContains(words) = condition {
            match facts.text_contains(file.id, words) {
                Some(true) => {}
                Some(false) => return Some(false),
                None => answer = None,
            }
        }
    }
    answer
}

fn names_type(types: &[String], extension: &str) -> bool {
    let extension = extension.trim_start_matches('.');
    !extension.is_empty() && types.iter().any(|one| one.eq_ignore_ascii_case(extension))
}

/// `None` when the file is already as the rule wants it.
fn act(
    rule: &Rule,
    file: &File,
    facts: &dyn Facts,
    claimed: &mut HashSet<(i64, String, String)>,
    room: bool,
) -> Option<(Proposed, Option<Blocked>)> {
    let (stem, extension) = split_name(&file.name);
    let named = rule.conditions.iter().any(
        |condition| matches!(condition, Condition::Type(types) if names_type(types, extension)),
    );
    let program = PROGRAMS.contains(&extension.trim_start_matches('.').to_lowercase().as_str());
    let mut blocked = if file.cloud_only {
        Some(Blocked::CloudOnly)
    } else {
        (program && !named).then_some(Blocked::Program)
    };
    let mut fill = |template: &str| {
        let Some((year, month, day)) = file.modified else {
            if template.contains('{') {
                blocked = blocked.or(Some(Blocked::NoDate));
            }
            return template.to_owned();
        };
        template
            .replace("{year}", &format!("{year:04}"))
            .replace("{month}", &format!("{month:02}"))
            .replace("{day}", &format!("{day:02}"))
    };
    let (to, wanted) = match &rule.then {
        Action::Tell => return Some((Proposed::Tell, None)),
        Action::SuggestMove(to) => {
            let to = Folder {
                root: to.root,
                path: fill(&to.path),
            };
            if is_same_or_below(&file.folder, &to) {
                return None;
            }
            (to, file.name.clone())
        }
        Action::SuggestRename(template) => {
            // Dates are filled in before the name, which may itself hold something in braces.
            let (before, after) = template.split_once("{name}")?;
            let (before, after) = (fill(before), fill(after));
            if stem.len() >= before.len() + after.len()
                && stem.starts_with(&before)
                && stem.ends_with(&after)
            {
                return None;
            }
            let name = format!("{before}{stem}{after}{extension}");
            if !is_part(&name) {
                blocked = blocked.or(Some(Blocked::BadName));
            }
            (file.folder.clone(), name)
        }
    };
    let (mut name, mut numbered) = (wanted.clone(), false);
    // Something that is not offered needs no free name, and neither does something that is only counted.
    if blocked.is_none() && room {
        let mut number = 1;
        while !claimed.insert((to.root, key(&to.path), key(&name))) || facts.name_taken(&to, &name)
        {
            let (stem, extension) = split_name(&wanted);
            number += 1;
            name = format!("{stem} ({number}){extension}");
            numbered = true;
        }
        if numbered && !fits(&name) {
            blocked = Some(Blocked::BadName);
        }
    }
    let proposed = if matches!(rule.then, Action::SuggestMove(_)) {
        Proposed::Move { to, name, numbered }
    } else {
        Proposed::Rename { name, numbered }
    };
    Some((proposed, blocked))
}

/// The longest name that the usual file systems take.
fn fits(name: &str) -> bool {
    if cfg!(windows) {
        name.encode_utf16().count() <= 255
    } else {
        name.len() <= 255
    }
}
