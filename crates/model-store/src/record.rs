//! What the store writes down beside each model.

use crate::{Checksum, Licence};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Real ones are under 2 KB.
pub const MAX_BYTES: u64 = 64 << 10;

/// Whether the file was compared with a checksum from its publisher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumStatus {
    /// The file has the checksum that the user expected.
    Matched,
    /// No expected checksum was given. The copy is exact, but whether the original is what its
    /// publisher released is unknown.
    Unknown,
}

impl fmt::Display for ChecksumStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Matched => "matches the expected checksum",
            Self::Unknown => "unknown",
        })
    }
}

/// One model in the store. All text in it is cleaned for display, and comes from outside.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// The checksum of the copy, which is also its ID.
    pub id: Checksum,
    /// The name of the original file, without its folder.
    pub file_name: String,
    /// The name the file gives itself.
    pub title: Option<String>,
    pub size: u64,
    pub licence: Licence,
    pub expected_checksum: ChecksumStatus,
    /// Unix milliseconds. `None` if the clock was before 1970.
    pub imported_at: Option<u64>,
}

/// Leaves the names out.
impl fmt::Debug for Model {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Model")
            .field("id", &self.id)
            .field("size", &self.size)
            .field("licence", &self.licence)
            .field("expected_checksum", &self.expected_checksum)
            .finish_non_exhaustive()
    }
}
