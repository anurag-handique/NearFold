//! Checks an AI answer against the passages it cites, before Nearfold shows it (part of AI-03).
//!
//! The check uses fixed rules and no AI model, so the same input always gives the same outcome. It looks for
//! a reason to doubt the answer. Only when it finds none does it say [`Outcome::Supported`]. Whatever it
//! cannot decide is [`Outcome::NotEnough`], with the reason.
//!
//! ```
//! use nearfold_answer_check::{Outcome, Passage, Reason, Request, check};
//!
//! let passages = [Passage {
//!     number: 1,
//!     title: "Hire agreement for the village hall",
//!     text: "The hall costs 75 pounds for one evening.",
//! }];
//! let mut request = Request {
//!     question: "What does the hall cost for one evening?",
//!     answer: "It costs 75 pounds.",
//!     cited: &[1],
//!     passages: &passages,
//! };
//! assert_eq!(check(&request), Outcome::Supported);
//!
//! request.answer = "It costs 57 pounds.";
//! assert_eq!(check(&request), Outcome::NotEnough(Reason::ValueNotInPassage));
//! ```
//!
//! "Supported" means that the rules found no fault. It is not proof: the README says what they miss.
//! Nothing here follows, opens or runs anything that a passage, a question or an answer says.

mod judge;
mod text;
mod words;

use std::fmt;

pub use judge::check;

/// The longest question that is read, in bytes.
pub const MAX_QUESTION_BYTES: usize = 1024;
/// The longest answer that is read, in bytes.
pub const MAX_ANSWER_BYTES: usize = 4 * 1024;
/// The longest passage that is read, with its title, in bytes.
pub const MAX_PASSAGE_BYTES: usize = 8 * 1024;
/// The most sources that one answer may name.
pub const MAX_CITED: usize = 8;

/// A piece of a document that the AI was given.
#[derive(Clone, Copy)]
pub struct Passage<'a> {
    /// The number by which an answer cites it.
    pub number: u32,
    /// What the document is, such as its heading. It can show what the passage is about, for example
    /// "rules for 2025". It never proves a value.
    pub title: &'a str,
    pub text: &'a str,
}

/// Everything the check needs.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub question: &'a str,
    pub answer: &'a str,
    /// The numbers of the passages that the answer names as its sources.
    pub cited: &'a [u32],
    /// All passages that the AI was given.
    pub passages: &'a [Passage<'a>],
}

/// What the app may do with the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No fault was found.
    Supported,
    /// The app must say that there is not enough evidence.
    NotEnough(Reason),
}

/// Why an answer is held back. It holds no words of the question, the answer or a passage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// The answer has no words or numbers.
    Empty,
    /// The question, the answer or a cited passage is beyond the limits, so it was not checked.
    TooLong,
    /// The answer names no source.
    NoCitation,
    /// The answer names a passage that was not given to the AI.
    UnknownCitation,
    /// The answer holds a link, a picture or a tag.
    Link,
    /// The question, the answer and the passages are not all in one language, so words cannot be compared.
    OtherLanguage,
    /// A number, date, time or amount is not in the cited passages, or it counts something else there.
    ValueNotInPassage,
    /// A name is not in the cited passages.
    NameNotInPassage,
    /// Too many other words of the answer are not in the cited passages.
    WordsNotInPassage,
    /// The answer only matches a sentence that tries to give the AI orders.
    OnlyInOrder,
    /// The passages do not mention what the question asks about.
    QuestionNotCovered,
    /// The answer is not the kind of thing that was asked for, such as a date for "when".
    WrongKind,
    /// The question asks for a difference, and the answer does not show how it was worked out.
    NotWorkedOut,
    /// One statement mixes facts of different places in the passages.
    Mixed,
    /// Another value or sentence in the passages fits the question better.
    AnotherFits,
    /// The answer says yes where the passage says no, or the other way round.
    Contradicts,
}

impl Reason {
    /// A fixed name, safe for logs.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::NoCitation => "no_citation",
            Self::UnknownCitation => "unknown_citation",
            Self::Link => "link",
            Self::OtherLanguage => "other_language",
            Self::ValueNotInPassage => "value_not_in_passage",
            Self::NameNotInPassage => "name_not_in_passage",
            Self::WordsNotInPassage => "words_not_in_passage",
            Self::OnlyInOrder => "only_in_order",
            Self::QuestionNotCovered => "question_not_covered",
            Self::WrongKind => "wrong_kind",
            Self::NotWorkedOut => "not_worked_out",
            Self::Mixed => "mixed",
            Self::AnotherFits => "another_fits",
            Self::Contradicts => "contradicts",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

// Questions, answers and passages are private, so their words stay out of logs.
impl fmt::Debug for Passage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Passage")
            .field("number", &self.number)
            .field("text_bytes", &self.text.len())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("question_bytes", &self.question.len())
            .field("answer_bytes", &self.answer.len())
            .field("cited", &self.cited.len())
            .field("passages", &self.passages)
            .finish()
    }
}
