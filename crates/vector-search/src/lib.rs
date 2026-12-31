//! Stores and searches vectors, for search by meaning (SRC-07, D-05).
//!
//! A vector is a list of numbers that a search model makes from a passage of text: passages that mean
//! nearly the same get vectors that point nearly the same way. This crate runs no model and sees no text.
//! It keeps one vector for each passage number and finds the closest ones, by comparing with every one of
//! them (exact search).
//!
//! 1. [`register`] switches on the engine, sqlite-vec, for a connection.
//! 2. [`Vectors::create`] makes the tables, inside the caller's own database, or opens them.
//! 3. [`Vectors::put`], [`Vectors::delete`] and [`Vectors::search`] do the work.
//!
//! Everything that changes vectors happens completely or not at all. Called inside a transaction, it becomes
//! part of that transaction. **Delete a passage and its vector in the same transaction:** SQLite can give
//! the number of a deleted passage to a new one, which would then be found by the old one's meaning.
//!
//! Vectors can give away what a text was about, so treat them like the text itself. A deleted vector is
//! overwritten with zeros in the database.
//!
//! sqlite-vec is mentioned nowhere outside this crate, so that it can be replaced (D-05). Errors hold no
//! values. Everything here blocks: call it away from the interface thread.

mod engine;
mod error;
mod vectors;

pub use engine::register;
pub use error::{Error, Result};
pub use vectors::{Hit, MAX_RESULTS, MAX_SIZE, Vectors};
