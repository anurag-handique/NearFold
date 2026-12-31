//! Understands code folders (DEV-01, DEV-02).
//!
//! - [`group`] sorts a list of file names into projects and finds configuration files.
//! - [`outline`] finds the definitions and comments in one Rust, TypeScript, JavaScript or Python file,
//!   with line numbers.
//!
//! Both work only on what they are given. This crate opens no file, starts no program, build script or
//! package tool, and has no network code. All names and text are untrusted: they are never followed,
//! and `Debug` output and errors leave them out.
//!
//! The readers here know enough of each language to tell code from comments and text. They are not
//! compilers: a definition made by a macro is not seen, and one inside a macro is seen as it is written.

mod languages;
mod outline;
mod projects;
mod text;
mod tokens;

pub use outline::{Comment, Definition, Kind, Limits, Outline, Reason, outline};
pub use projects::{Config, Ecosystem, FileInfo, Groups, Language, Project, Role, group};
