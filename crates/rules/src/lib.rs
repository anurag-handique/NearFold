//! File rules made by the person (ORG-06), and the checks for rules that a model wrote (ADV-04).
//!
//! A rule only ever leads to a [`Proposal`]. This crate has no file access, starts no program and has no
//! network code. There is no action that deletes, opens or runs something, so no rule can ask for it.
//!
//! A rule is off when it is made and after every change. [`RuleSet::turn_on`] needs a complete
//! [`Preview`] of exactly that rule.

mod check;
mod model;
mod run;
mod set;
mod words;

pub use check::{Problem, check, is_part as is_name};
pub use model::{MODEL_EXAMPLE, Refused, model_schema, read_model_rule};
pub use run::{Blocked, Facts, File, Happened, Outcome, Preview, Proposal, Proposed, preview};
pub use set::{Entry, NotTurnedOn, RuleSet};
pub use words::{Doubt, describe, doubts};

use serde::{Deserialize, Serialize};

/// A folder inside an approved one. `path` has '/' between names and is empty for the approved folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub root: i64,
    #[serde(default)]
    pub path: String,
}

/// An approved folder, as far as rules need to know it.
#[derive(Debug, Clone)]
pub struct Root {
    pub id: i64,
    /// What the person calls it, such as "Downloads".
    pub name: String,
    /// The drive it is on. `None` when that is not known.
    pub volume: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    pub when: When,
    pub folder: Folder,
    /// Also in the folders below it.
    #[serde(default)]
    pub below: bool,
    /// All of them must hold. Empty: every file.
    #[serde(default)]
    pub conditions: Vec<Condition>,
    pub then: Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    New,
    NewOrChanged,
}

/// Lists mean "any of these". Upper and lower case are the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// File types without the dot, such as "pdf".
    Type(Vec<String>),
    /// The name without its type.
    NameContains(Vec<String>),
    TextContains(Vec<String>),
    /// In bytes.
    LargerThan(u64),
    SmallerThan(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// The path may hold {year} and {month}, from the day the file was last changed.
    SuggestMove(Folder),
    /// The new name without its type, which always stays. Holds {name} once, and may hold {year},
    /// {month} and {day}.
    SuggestRename(String),
    /// Only tells the person about the file.
    Tell,
}

/// How this system compares names.
fn key(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

/// True for the folder itself too. Compares whole names, so "Docs2" is not inside "Docs".
fn is_same_or_below(folder: &Folder, top: &Folder) -> bool {
    if folder.root != top.root {
        return false;
    }
    let (path, top) = (key(&folder.path), key(&top.path));
    top.is_empty()
        || path
            .strip_prefix(&top)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The name without its type, and the type with its dot. ".gitignore" has no type.
fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}
