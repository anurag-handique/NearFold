//! Reads the documents inside a ZIP file without writing anything to disk (ARC-02), and unpacks chosen
//! items to a folder that the person approved (ARC-03).
//!
//! Every ZIP is treated as hostile:
//! - [`list_zip`](nearfold_extract_office::list_zip) checks it first, and refuses overlapping items,
//!   too many items and suspicious compression.
//! - A ZIP inside a ZIP is never opened, so the depth is always one.
//! - Sizes are counted while unpacking. An item that holds more or less than it claims is refused.
//! - The name in front of an item's data must match the one in the directory.
//! - Nothing inside is run, and links are never created or followed.
//!
//! [`read_documents`] belongs in the separate process that reads documents. [`plan`] and [`unpack`]
//! need to reach the person's folder, and belong behind the approval.

mod item;
mod platform;
mod read;
mod unpack;

// Time limit, cancelling and buffering, compiled from the same file as in the Office reader, so that a fix
// there is a fix here. It cannot be reached through that crate's public interface.
#[allow(dead_code)]
#[path = "../../extract-office/src/guard.rs"]
mod guard;

/// The names that the shared file above expects.
mod types {
    pub use nearfold_extract_office::{Limits, Reason};
}

pub use platform::Mark;
pub use read::{Event, Pick, ReadLimits, ReadReport, by_name, read_documents};
pub use unpack::{
    Error, Failure, Plan, Planned, Problem, UnpackLimits, UnpackReport, plan, unpack,
};
