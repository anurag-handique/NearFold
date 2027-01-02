//! Questions and answers of earlier days, only when the person chose to keep them. In `questions.json` beside the
//! index, not encrypted, as the index is not. Deleting the index deletes them too, because answers quote documents.

use crate::vault::{read, write};
use neofile_core::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const HISTORY: &str = "assistant.history";
const DAY_MS: i64 = 86_400_000;
const MOST_TALKS: usize = 200;
const MOST_BYTES: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Talk {
    id: i64,
    /// When something was last asked in it.
    at: i64,
    /// As the interface shows them. Nothing here acts on what they say.
    turns: Vec<Value>,
}

pub struct Talks {
    file: PathBuf,
    writing: Mutex<()>,
}

/// For how many days. `None` when nothing is kept.
fn days(settings: &BTreeMap<&'static str, String>) -> Option<i64> {
    settings.get(HISTORY)?.parse().ok()
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0))
}

impl Talks {
    pub fn new(data: &Path) -> Self {
        Self {
            file: data.join("questions.json"),
            writing: Mutex::new(()),
        }
    }

    pub fn get(&self, settings: &BTreeMap<&'static str, String>) -> Vec<Talk> {
        let Some(days) = days(settings) else {
            return Vec::new();
        };
        let mut talks: Vec<Talk> = read(&self.file).unwrap_or_default();
        talks.retain(|talk| now_ms() - talk.at <= days * DAY_MS);
        talks
    }

    /// In place of those that were kept.
    pub fn save(
        &self,
        settings: &BTreeMap<&'static str, String>,
        mut talks: Vec<Talk>,
    ) -> Result<()> {
        let Some(days) = days(settings) else {
            return Ok(());
        };
        talks.retain(|talk| now_ms() - talk.at <= days * DAY_MS);
        talks.sort_by_key(|talk| -talk.at);
        talks.truncate(MOST_TALKS);
        // The oldest go first when there is too much.
        while serde_json::to_vec(&talks).map_or(0, |bytes| bytes.len()) > MOST_BYTES {
            if talks.pop().is_none() {
                break;
            }
        }
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        write(&self.file, &talks)
    }

    /// Switched off means that nothing is kept.
    pub fn follow(&self, settings: &BTreeMap<&'static str, String>) {
        if days(settings).is_none() {
            let _ = self.forget();
        }
    }

    pub fn forget(&self) -> Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        match fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(Error::new(
                ErrorCode::Unavailable,
                "The questions could not be deleted. Another program may be using them.",
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn talk(id: i64, days_ago: i64) -> Talk {
        Talk {
            id,
            at: now_ms() - days_ago * DAY_MS,
            turns: vec![Value::from("a question")],
        }
    }

    #[test]
    fn questions_are_kept_only_when_chosen_and_only_so_long() {
        let temp = tempfile::tempdir().unwrap();
        let talks = Talks::new(temp.path());
        let file = temp.path().join("questions.json");
        let choose = |value: &str| BTreeMap::from([(HISTORY, value.to_owned())]);
        talks.save(&choose("off"), vec![talk(1, 0)]).unwrap();
        assert!(!file.exists());
        talks
            .save(&choose("30"), vec![talk(1, 29), talk(2, 31), talk(3, 1)])
            .unwrap();
        let ids = |settings: &str| -> Vec<i64> {
            let kept = talks.get(&choose(settings));
            kept.iter().map(|talk| talk.id).collect()
        };
        assert_eq!(ids("30"), [3, 1]);
        assert_eq!(ids("7"), [3]);
        assert!(ids("off").is_empty());
        talks.follow(&choose("7"));
        assert!(file.exists());
        talks.follow(&choose("off"));
        assert!(!file.exists());
        talks.forget().unwrap();
    }

    #[test]
    fn a_damaged_file_counts_as_none() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("questions.json"), "[{").unwrap();
        let settings = BTreeMap::from([(HISTORY, "7".to_owned())]);
        assert!(Talks::new(temp.path()).get(&settings).is_empty());
    }
}
