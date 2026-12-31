//! Suggests a category, tags and a name for a file (AI-07), and folders for the files of one folder (ORG-05).
//!
//! It only proposes. This crate opens no file, moves nothing and starts no program: it makes a
//! [`Question`](nearfold_model_runner::Question) for the model, and turns the
//! [`Answer`](nearfold_model_runner::Answer) into a proposal with fixed rules. What a person accepts still
//! has to pass the organiser's planner, preview and approval.
//!
//! | | For one file | For a folder |
//! |---|---|---|
//! | Ask | [`file_question`] | [`folder_question`] |
//! | Read the answer | [`read_file_answer`] | [`read_folder_answer`] |
//! | Result | [`Suggestion`] | [`Proposal`] |
//!
//! The model is not trusted. It never sends a path: names are built here, the ending of a file is always
//! kept, and every file is placed by rules. What it says about a document is compared with the text of the
//! document, and [`Confidence`] comes from that comparison, never from the model.

mod file;
mod folders;
mod kinds;
mod names;
mod words;

use nearfold_model_runner::{Answer, Message, Question, Role};
use serde::de::DeserializeOwned;
use std::fmt;

pub use file::{
    Confidence, File, FileDate, MAX_SHOWN_BYTES, Suggestion, file_question, read_file_answer,
};
pub use folders::{
    Blocked, DateFrom, Folder, Left, Loose, MAX_REQUEST_BYTES, Matched, Move, Proposal, WhyLeft,
    folder_question, read_folder_answer,
};
pub use kinds::{Category, Kind};
pub use names::NameProblem;
pub use nearfold_fields::Span;

/// Why there is no suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Problem {
    /// The file has no text that could be read, or the request is empty.
    NoText,
    /// The request is longer than [`MAX_REQUEST_BYTES`].
    TooLong,
    /// The answer was cut off, so it is not used.
    CutOff,
    /// The answer is not in the form that was asked for, or it holds a folder name that cannot be used.
    BadAnswer,
    /// No file would get a new place.
    NothingToPropose,
}

impl Problem {
    /// A fixed code for the log. Never holds a name, a request or document text.
    pub fn code(self) -> &'static str {
        match self {
            Self::NoText => "no_text",
            Self::TooLong => "too_long",
            Self::CutOff => "cut_off",
            Self::BadAnswer => "bad_answer",
            Self::NothingToPropose => "nothing_to_propose",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Problem {}

/// The data goes in as JSON in the user's message, so that text in it cannot end the data early.
fn question(
    instructions: &str,
    data: &serde_json::Value,
    schema: serde_json::Value,
    max_tokens: u32,
) -> Question {
    // Models mark who is speaking with words in angle brackets. A document must not be able to write one.
    let data = data.to_string().replace('<', "‹").replace('>', "›");
    Question {
        messages: vec![
            Message {
                role: Role::System,
                text: instructions.to_owned(),
            },
            Message {
                role: Role::User,
                text: data,
            },
        ],
        max_tokens,
        schema: Some(schema),
    }
}

fn parse<T: DeserializeOwned>(answer: &Answer) -> Result<T, Problem> {
    if !answer.complete {
        return Err(Problem::CutOff);
    }
    if answer.text.len() > 16 * 1024 {
        return Err(Problem::BadAnswer);
    }
    serde_json::from_str(&answer.text).map_err(|_| Problem::BadAnswer)
}
