//! Reads a rule that a language model wrote from the person's words. The answer is untrusted text.

use crate::check::{Problem, check};
use crate::{Root, Rule};

const LONGEST: usize = 16 << 10;

/// The form that a model has to answer in.
pub const MODEL_EXAMPLE: &str = r#"{
  "name": "Invoices in Downloads",
  "when": "new",
  "folder": { "root": 1, "path": "" },
  "below": false,
  "conditions": [
    { "type": ["pdf"] },
    { "text_contains": ["invoice"] }
  ],
  "then": { "suggest_move": { "root": 2, "path": "Invoices/{year}" } }
}"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Not one rule in the expected form. Anything unknown in it leads here too, never to a guess.
    NotARule,
    Problems(Vec<Problem>),
}

/// The result is a rule to show and edit. It is not kept, not on, and says nothing about whether it is
/// what the person meant: show [`crate::describe`] and [`crate::doubts`] with it.
pub fn read_model_rule(answer: &str, roots: &[Root]) -> Result<Rule, Refused> {
    if answer.len() > LONGEST {
        return Err(Refused::NotARule);
    }
    let rule: Rule = serde_json::from_str(answer).map_err(|_| Refused::NotARule)?;
    let problems = check(&rule, roots);
    if problems.is_empty() {
        Ok(rule)
    } else {
        Err(Refused::Problems(problems))
    }
}
