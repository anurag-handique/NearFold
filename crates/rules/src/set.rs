//! The person's rules, and which of them are on.

use crate::check::{Problem, check};
use crate::run::{Facts, File, Outcome, Preview, run};
use crate::{Action, Folder, Root, Rule, is_same_or_below};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;

const RULES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    id: i64,
    on: bool,
    rule: Rule,
}

impl Entry {
    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn rule(&self) -> &Rule {
        &self.rule
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotTurnedOn {
    NoSuchRule,
    /// The preview is of another rule, or of this one before it was changed.
    OtherPreview,
    /// The preview was stopped before the end.
    PreviewNotComplete,
    /// It no longer passes the check.
    Broken,
}

/// In the order in which they are tried.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleSet {
    entries: Vec<Entry>,
    /// Numbers are not used again, so that an old suggestion never points to a newer rule.
    last_id: i64,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    last_id: i64,
    entries: Vec<serde_json::Value>,
}

impl RuleSet {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The new rule is off.
    pub fn add(&mut self, rule: Rule, roots: &[Root]) -> Result<i64, Vec<Problem>> {
        accept(&rule, roots)?;
        if self.entries.len() >= RULES {
            return Err(vec![Problem::TooManyRules]);
        }
        self.last_id += 1;
        self.entries.push(Entry {
            id: self.last_id,
            on: false,
            rule,
        });
        Ok(self.last_id)
    }

    /// A changed rule is off again. `false` when there is no such rule.
    pub fn change(&mut self, id: i64, rule: Rule, roots: &[Root]) -> Result<bool, Vec<Problem>> {
        accept(&rule, roots)?;
        let Some(entry) = self.entry(id) else {
            return Ok(false);
        };
        if entry.rule != rule {
            entry.on = false;
            entry.rule = rule;
        }
        Ok(true)
    }

    pub fn remove(&mut self, id: i64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() < before
    }

    pub fn turn_on(
        &mut self,
        id: i64,
        preview: &Preview,
        roots: &[Root],
    ) -> Result<(), NotTurnedOn> {
        let entry = self.entry(id).ok_or(NotTurnedOn::NoSuchRule)?;
        if entry.rule != preview.rule {
            return Err(NotTurnedOn::OtherPreview);
        }
        if !check(&entry.rule, roots).is_empty() || !preview.outcome().broken.is_empty() {
            return Err(NotTurnedOn::Broken);
        }
        if preview.outcome().cancelled {
            return Err(NotTurnedOn::PreviewNotComplete);
        }
        entry.on = true;
        Ok(())
    }

    pub fn turn_off(&mut self, id: i64) -> bool {
        self.entry(id).map(|entry| entry.on = false).is_some()
    }

    /// What the rules that are on suggest for these files.
    pub fn suggest(
        &self,
        roots: &[Root],
        files: impl IntoIterator<Item = File>,
        facts: &dyn Facts,
        cancel: &AtomicBool,
    ) -> Outcome {
        let on: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.on)
            .map(|entry| (entry.id, &entry.rule))
            .collect();
        run(&on, roots, files, facts, cancel)
    }

    /// Rules that are on and could send a file on to `id`'s folder again, so that the suggestions would
    /// never end. Looks at folders only, so the conditions may still prevent it. For a warning.
    pub fn circle(&self, id: i64) -> Vec<i64> {
        let moves: Vec<(i64, &Rule, &Folder)> = self
            .entries
            .iter()
            .filter(|entry| entry.on || entry.id == id)
            .filter_map(|entry| match &entry.rule.then {
                Action::SuggestMove(to) => Some((entry.id, &entry.rule, to)),
                _ => None,
            })
            .collect();
        let next = |from: i64| -> Vec<i64> {
            let Some((_, _, to)) = moves.iter().find(|(id, ..)| *id == from) else {
                return Vec::new();
            };
            moves
                .iter()
                .filter(|(id, rule, _)| *id != from && looks_in(rule, to))
                .map(|(id, ..)| *id)
                .collect()
        };
        let reach = |start: i64| -> Vec<i64> {
            let (mut met, mut open) = (Vec::new(), vec![start]);
            while let Some(one) = open.pop() {
                for other in next(one) {
                    if !met.contains(&other) {
                        met.push(other);
                        open.push(other);
                    }
                }
            }
            met
        };
        let mut circle: Vec<i64> = reach(id)
            .into_iter()
            .filter(|other| *other != id && reach(*other).contains(&id))
            .collect();
        circle.sort_unstable();
        circle
    }

    /// For the app to store.
    pub fn save(&self) -> String {
        serde_json::json!({ "last_id": self.last_id, "entries": self.entries }).to_string()
    }

    /// Reads what [`Self::save`] wrote. A rule that cannot be read is left out, and the second value says
    /// how many. `None` when nothing can be read.
    pub fn load(text: &str) -> Option<(Self, usize)> {
        let saved: Saved = serde_json::from_str(text).ok()?;
        let all = saved.entries.len();
        let mut set = Self {
            entries: Vec::new(),
            last_id: saved.last_id.max(0),
        };
        for value in saved.entries {
            if let Ok(entry) = serde_json::from_value::<Entry>(value)
                && set.entry(entry.id).is_none()
                && set.entries.len() < RULES
            {
                set.last_id = set.last_id.max(entry.id);
                set.entries.push(entry);
            }
        }
        let lost = all - set.entries.len();
        Some((set, lost))
    }

    fn entry(&mut self, id: i64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }
}

fn accept(rule: &Rule, roots: &[Root]) -> Result<(), Vec<Problem>> {
    let problems = check(rule, roots);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Whether a file moved to `to` could be in the folder of `rule`.
fn looks_in(rule: &Rule, to: &Folder) -> bool {
    // {year} and {month} can become any name, so only what comes before them is certain.
    let (certain, open) = match to.path.find('{') {
        Some(at) => (
            to.path[..at].rfind('/').map_or("", |end| &to.path[..end]),
            true,
        ),
        None => (to.path.as_str(), false),
    };
    let certain = Folder {
        root: to.root,
        path: certain.to_owned(),
    };
    (is_same_or_below(&certain, &rule.folder)
        && (rule.below || !open && is_same_or_below(&rule.folder, &certain)))
        || open && is_same_or_below(&rule.folder, &certain)
}
