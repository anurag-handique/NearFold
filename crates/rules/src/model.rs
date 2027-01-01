//! Reads a rule that a language model wrote from the person's words. The answer is untrusted text.

use crate::check::{Problem, check};
use crate::{Action, Root, Rule};
use serde_json::{Value, json};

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

/// The same form as a JSON schema, so that the model cannot write a word where a list has to be.
/// `roots` are the approved folders.
pub fn model_schema(roots: &[i64]) -> Value {
    fn one(name: &str, of: &Value) -> Value {
        json!({ "type": "object", "properties": { name: of }, "required": [name], "additionalProperties": false })
    }
    let folder = json!({
        "type": "object",
        "properties": { "root": { "enum": roots }, "path": { "type": "string", "maxLength": 200 } },
        "required": ["root", "path"],
        "additionalProperties": false,
    });
    let words = json!({
        "type": "array", "minItems": 1, "maxItems": 10, "items": { "type": "string", "maxLength": 60 },
    });
    let bytes = json!({ "type": "integer", "minimum": 0 });
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "maxLength": 60 },
            "when": { "enum": ["new", "new_or_changed"] },
            "folder": folder,
            "below": { "type": "boolean" },
            "conditions": {
                "type": "array",
                "maxItems": 5,
                "items": { "anyOf": [
                    one("type", &words),
                    one("name_contains", &words),
                    one("text_contains", &words),
                    one("larger_than", &bytes),
                    one("smaller_than", &bytes),
                ] },
            },
            "then": { "anyOf": [
                one("suggest_move", &folder),
                one("suggest_rename", &json!({ "type": "string", "maxLength": 120 })),
                { "const": "tell" },
            ] },
        },
        "required": ["name", "when", "folder", "below", "conditions", "then"],
        "additionalProperties": false,
    })
}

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
    let mut rule: Rule = serde_json::from_str(answer).map_err(|_| Refused::NotARule)?;
    if let Action::SuggestMove(to) = &mut rule.then {
        to.path = with_braces(&to.path);
    }
    let problems = check(&rule, roots);
    if problems.is_empty() {
        Ok(rule)
    } else {
        Err(Refused::Problems(problems))
    }
}

/// Small models write "Invoices/year" or "Invoices/by year" for "Invoices/{year}". The person sees the folder before it is kept.
fn with_braces(path: &str) -> String {
    path.split('/')
        .map(|part| match part.to_lowercase().as_str() {
            "year" | "by year" => "{year}",
            "month" | "by month" => "{month}",
            _ => part,
        })
        .collect::<Vec<_>>()
        .join("/")
}
