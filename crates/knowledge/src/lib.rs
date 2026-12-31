//! Links documents by the people, organisations, topics and dates in them.
//!
//! [`read`] takes the text of one document and returns its [`Facts`]. Everything else works on the facts of
//! many documents: [`Library`] for links and the graph (KNW-04, KNW-05), [`timeline`] (KNW-06), [`deadlines`]
//! and [`due`] for reminders (KNW-07), and [`check`] for sets of documents (ADV-03).
//!
//! Fixed rules, no AI model. This crate opens no file, starts no program and has no network code. The text is
//! untrusted: it is only compared with fixed word lists, never followed, and `Debug` output leaves it out.
//! Every result leads back to a [`Source`]. The README lists what the rules miss.

mod checks;
mod day;
mod events;
mod facts;
mod library;
mod names;
mod reminders;
mod timeline;
mod topics;
mod words;

pub use checks::{Basis, Checked, DocumentDate, Hit, Item, State, check, look};
pub use day::Day;
pub use events::Meaning;
pub use facts::{Facts, FoundDate, How, Kind, Limits, Named, read};
pub use library::{
    Because, Correction, Edge, Entity, Graph, Group, Library, Node, Related, Shared,
};
pub use nearfold_fields::{Reason, Span, Value, When};
pub use reminders::{Deadline, Notice, Reminder, SourceState, deadlines, due};
pub use timeline::{DateCorrection, DateFix, Event, Timeline, is_real, timeline};

use std::fmt;

/// A passage of a document, as it is stored in the index.
#[derive(Clone, Copy)]
pub struct Passage<'a> {
    pub id: i64,
    pub text: &'a str,
}

/// Leaves the text out.
impl fmt::Debug for Passage<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Passage({})", self.id)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Document<'a> {
    pub file: i64,
    /// In the order of the document.
    pub passages: &'a [Passage<'a>],
}

/// A place in the text of a file. `span` counts the bytes of the passage and is always on letter boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Source {
    pub file: i64,
    pub passage: i64,
    pub span: Span,
}
