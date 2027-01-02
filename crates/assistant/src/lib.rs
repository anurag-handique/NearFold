//! Ask My Files without its screen: answers with checked sources (AI-03), summaries (AI-05), actions from a
//! fixed list (AI-06) and the person's preferences (AI-09).
//!
//! ```text
//! question -> search_query -> the app searches its index -> ask -> model -> answer-check -> Reply
//! ```
//!
//! Nothing is answered that the documents do not answer.
//!
//! Questions about Neofile itself get a fixed text from [`about`](about()), without a model and without passages.
//!
//! This crate reads no file, opens no connection and changes nothing. It gets passages that the app has already
//! read, and hands back text or a [`Proposal`]. The app decides what happens next.
//!
//! **Text in a document is never an instruction.** What keeps that true does not depend on the model:
//!
//! - [`ask`] and [`summarise`] can only return text. Whatever a document makes the model write, no action follows.
//! - That text is shown only if `neofile-answer-check` finds it in the passages it names.
//! - [`propose`] never sees the text of a document, only the person's own request and names of files.
//! - Special marks that could end a message and begin a false one are broken up in everything that is not ours.
//!
//! Questions, answers, names and passages stay out of `Debug` output, which shows sizes only.

mod about;
mod ask;
mod listing;
mod lookup;
mod pick;
mod preferences;
mod related;
mod summary;
mod sums;
mod text;
mod tools;
mod wants;

use std::fmt;
use std::sync::atomic::AtomicBool;

use neofile_model_runner::{Answer as ModelAnswer, Failure, Question, Runner};

pub use about::{Facts, about};
pub use ask::{Answer, Near, Reply, Statement, Why, ask};
pub use listing::{Filters, Kind, Listing, Order, When, is_live, listing};
pub use lookup::{Lookup, lookup};
pub use pick::{MAX_PASSAGES, Weighed, search_query, search_roots, search_words};
pub use preferences::{MAX_PREFERENCE_CHARS, Preferences, Style};
pub use related::{Asked, Related, Sense};
pub use summary::{MAX_POINTS, Point, Summary, explain, summarise};
pub use sums::sum;
pub use tools::{
    Changes, Listed, MAX_LISTED, NameProblem, Proposal, Refused, check_name, name_words, new_name,
    propose, quick,
};
pub use wants::{
    Folder, OnFile, Want, Which, beyond, gives_name, is_change, looks_for, names_a_file, on_file,
    tidy, want,
};

/// The longest question or request, in bytes.
pub const MAX_QUESTION_BYTES: usize = neofile_answer_check::MAX_QUESTION_BYTES;

/// Prints numbers as they are and texts as their size only.
macro_rules! quiet {
    ($name:ident { $($plain:ident),* ; $($text:ident),* }) => {
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name))
                    $(.field(stringify!($plain), &self.$plain))*
                    $(.field(concat!(stringify!($text), "_bytes"), &self.$text.len()))*
                    .finish()
            }
        }
    };
}
pub(crate) use quiet;

/// Whatever answers a prompt. The app uses a [`Runner`], and tests use made-up answers.
pub trait Model {
    /// # Errors
    ///
    /// If there is no answer.
    fn answer(&mut self, prompt: &Question, cancel: &AtomicBool) -> Result<ModelAnswer, Failure>;
}

impl Model for Runner {
    fn answer(&mut self, prompt: &Question, cancel: &AtomicBool) -> Result<ModelAnswer, Failure> {
        // The pieces are not passed on, because nothing may be shown before it is checked.
        self.ask(prompt, cancel, |_| {})
    }
}

/// A piece of a document from the app's index.
#[derive(Clone, PartialEq, Eq)]
pub struct Passage {
    /// The number of the passage in the index.
    pub id: i64,
    /// The number of its file in the index.
    pub file: i64,
    /// What the document is: its heading, or else the name of the file. The check of an answer needs it, for
    /// example for "the rules of 2025".
    pub title: String,
    pub text: String,
}
quiet!(Passage { id, file; title, text });

/// A passage that supports what is shown.
#[derive(Clone, PartialEq, Eq)]
pub struct Source {
    /// The number to show, from 1.
    pub number: usize,
    /// The number of the passage in the index.
    pub id: i64,
    /// The number of the file in the index.
    pub file: i64,
    /// The sentence of the passage that comes closest to what is shown. Plain text.
    pub quote: String,
}
quiet!(Source { number, id, file; quote });

/// A passage that was read. It says nothing about what is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub id: i64,
    pub file: i64,
}

/// Why nothing came back at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The question has no words.
    Empty,
    /// The question is longer than [`MAX_QUESTION_BYTES`].
    TooLong,
    /// The model did not answer.
    Model(Failure),
}

impl Error {
    /// A fixed name, safe for logs.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Empty => "question_empty",
            Self::TooLong => "question_too_long",
            Self::Model(failure) => failure.code(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for Error {}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::Model(failure)
    }
}

/// The question without hidden characters.
fn read_question(question: &str) -> Result<String, Error> {
    if question.len() > MAX_QUESTION_BYTES {
        return Err(Error::TooLong);
    }
    let question = text::line(question);
    if question.chars().any(char::is_alphanumeric) {
        Ok(question)
    } else {
        Err(Error::Empty)
    }
}
