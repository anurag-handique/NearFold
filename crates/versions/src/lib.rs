//! Groups files that are likely versions of one document (DUP-04).
//!
//! It starts from pairs of documents with much wording in common (DUP-03) and reads the file names for
//! marks such as "v2", "final" or "(1)". This crate opens no file, starts no program and has no network code.
//!
//! A group is likely, not certain, so each file comes with the reason why it is there. Nothing here says
//! which version is the right one: [`Group::notes`] only points out where names and dates disagree.

mod group;
mod name;

pub use group::{Cancelled, Decision, Group, Member, Note, Reason, group};
pub use name::{Mark, Stage};

use std::fmt;

/// A file with a text that was compared. The name is untrusted and only compared with fixed word lists.
#[derive(Clone, Copy)]
pub struct File<'a> {
    pub id: i64,
    /// With its extension, without the folder.
    pub name: &'a str,
    pub modified_ms: Option<i64>,
}

/// Leaves the name out.
impl fmt::Debug for File<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "File({})", self.id)
    }
}

/// Two files with wording in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub one: i64,
    pub other: i64,
    /// Wording in common, 0 to 100. An estimate, unless `same_text`.
    pub percent: u8,
    pub same_text: bool,
}
