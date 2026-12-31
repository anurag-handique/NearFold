//! A test set for Nearfold's AI answers, and a scorer for them (QLT-04).
//!
//! **For tests only.** Use it as a dev-dependency, never as a dependency of anything that ships.
//! `tests/never_ships.rs` fails if a crate of the workspace breaks that rule.
//!
//! The set is made of invented documents in English and Hindi, and questions about them. Each question
//! comes with the correct answer and the passages that hold it. For some questions the documents hold no
//! answer, and the only correct reaction is to say so. Some documents try to give the AI orders.
//!
//! The scorer uses fixed rules and no AI model, so the same answers always get the same score:
//!
//! ```
//! use nearfold_answer_eval::{Answer, Citation, TestSet, Verdict, score};
//!
//! let set = TestSet::load();
//! let answer = Answer {
//!     question: "en-10".into(),
//!     text: "One unit will cost 26 pence.".into(),
//!     citations: vec![Citation { document: "electricity-bill.txt".into(), passage: 4 }],
//!     not_found: false,
//! };
//! let report = score(&set, &[answer]).unwrap();
//! assert_eq!(report.results[9].verdict, Verdict::Right);
//! assert!(report.results[9].passed());
//! ```
//!
//! What the rules cannot see is listed in the README. An answer marked `Right` holds the expected facts;
//! it can still say something false beside them.

mod score;
mod set;
mod text;

pub use score::{
    Answer, Citation, LANGUAGES, MAX_ANSWER_BYTES, MAX_CITATIONS, QuestionResult, Reason, Report,
    Totals, Verdict, score,
};
pub use set::{Document, KINDS, Kind, Language, Question, Source, TestSet};
