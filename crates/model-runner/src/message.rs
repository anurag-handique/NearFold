//! What the app and the host say to each other: one JSON object on each line.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, BufRead, Read, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The app's own instructions. Never put document text here.
    System,
    User,
    Assistant,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    #[serde(rename = "content")]
    pub text: String,
}

/// `Debug` shows sizes only.
#[derive(Clone, Serialize, Deserialize)]
pub struct Question {
    pub messages: Vec<Message>,
    /// The longest answer, in tokens (pieces of words).
    pub max_tokens: u32,
    /// A JSON schema that the answer must follow.
    pub schema: Option<serde_json::Value>,
}

/// What a model is for. One file does one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// Writes answers: [`Runner::ask`](crate::Runner::ask).
    Answers,
    /// Turns text into lists of numbers for search by meaning: [`Runner::vectors`](crate::Runner::vectors).
    Search,
}

/// `Debug` shows sizes only.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    /// False when the answer reached `max_tokens` and was cut off.
    pub complete: bool,
    pub question_tokens: u32,
    pub answer_tokens: u32,
}

impl fmt::Debug for Message {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?} ({} bytes)", self.role, self.text.len())
    }
}

impl fmt::Debug for Question {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Question")
            .field("messages", &self.messages)
            .field("max_tokens", &self.max_tokens)
            .field("schema", &self.schema.is_some())
            .finish()
    }
}

impl fmt::Debug for Answer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Answer")
            .field("bytes", &self.text.len())
            .field("complete", &self.complete)
            .field("question_tokens", &self.question_tokens)
            .field("answer_tokens", &self.answer_tokens)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// The model file is not on the list of files that may be opened.
    NotTrusted,
    /// The model file is missing, a link, only in the cloud, or cannot be read.
    ModelUnreadable,
    /// The model file changed after it was checked.
    ModelChanged,
    /// One of the two programs is missing or did not start.
    NotAvailable,
    /// llama.cpp is older than [`OLDEST_BUILD`](crate::OLDEST_BUILD).
    ProgramTooOld,
    /// The system could not lock the process down, so it was not used.
    NotConfined,
    /// llama-server ended while it opened the model. Too little memory is one possible reason.
    ModelNotLoaded,
    /// The question, or one of the texts, does not fit in the model's context.
    TooLong,
    /// llama-server refused the question, for example because of a schema that it cannot follow.
    Rejected,
    /// The time for an answer, or for starting, was over.
    TimedOut,
    /// Nothing came for too long. The process was ended.
    Stalled,
    /// The process ended or sent something that makes no sense. This includes running out of memory.
    Crashed,
    Cancelled,
}

impl Failure {
    /// A fixed code for the log. Never holds a path, a question or an answer.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotTrusted => "not_trusted",
            Self::ModelUnreadable => "model_unreadable",
            Self::ModelChanged => "model_changed",
            Self::NotAvailable => "not_available",
            Self::ProgramTooOld => "program_too_old",
            Self::NotConfined => "not_confined",
            Self::ModelNotLoaded => "model_not_loaded",
            Self::TooLong => "too_long",
            Self::Rejected => "rejected",
            Self::TimedOut => "timed_out",
            Self::Stalled => "stalled",
            Self::Crashed => "crashed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Failure {}

/// Tells one state of one file from any other, without reading it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    /// Linux: device, file number, and the times of the last change to the contents and to the file.
    /// Windows needs none of it, because the app keeps others from changing the file.
    pub identity: [i64; 6],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Setup {
    pub server: String,
    pub model: String,
    pub stamp: Stamp,
    /// An empty folder for the socket. Linux only.
    pub folder: Option<String>,
    pub purpose: Purpose,
    pub memory_bytes: u64,
    pub threads: u32,
    pub context_tokens: u32,
}

#[derive(Serialize, Deserialize)]
pub enum Request {
    Setup(Setup),
    Ask {
        id: u64,
        question: Question,
    },
    /// Vectors for these texts, in the same order.
    Read {
        id: u64,
        texts: Vec<String>,
    },
    Cancel {
        id: u64,
    },
}

#[derive(Serialize, Deserialize)]
pub enum Reply {
    Ready,
    NotReady(Failure),
    Started {
        id: u64,
    },
    /// The model is still reading the question.
    Working {
        id: u64,
    },
    Text {
        id: u64,
        text: String,
    },
    Done {
        id: u64,
        complete: bool,
        question_tokens: u32,
        answer_tokens: u32,
    },
    Vectors {
        id: u64,
        vectors: Vec<Vec<f32>>,
    },
    Failed {
        id: u64,
        failure: Failure,
    },
}

pub fn write_line(output: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    output.write_all(&line)?;
    output.flush()
}

/// `None` at the end, and for a line that is too long or not a message.
pub fn read_line<T: DeserializeOwned>(input: &mut impl BufRead, longest: u64) -> Option<T> {
    let mut line = Vec::new();
    input.take(longest).read_until(b'\n', &mut line).ok()?;
    if line.pop() != Some(b'\n') {
        return None;
    }
    serde_json::from_slice(&line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_and_codes_hold_no_text() {
        let question = Question {
            messages: vec![Message {
                role: Role::User,
                text: "secret".into(),
            }],
            max_tokens: 5,
            schema: Some("secret".into()),
        };
        let answer = Answer {
            text: "secret".into(),
            complete: true,
            question_tokens: 1,
            answer_tokens: 1,
        };
        assert!(!format!("{question:?} {answer:?}").contains("secret"));
        assert_eq!(Failure::TooLong.to_string(), "too_long");
    }

    #[test]
    fn a_line_is_refused_when_it_is_cut_off_or_too_long() {
        let read = |text: &str| read_line::<Reply>(&mut text.as_bytes(), 20).is_some();
        assert!(read("\"Ready\"\n"));
        assert!(!read("\"Ready\""));
        assert!(!read("             \"Ready\"\n"));
        assert!(!read("nonsense\n"));
        assert!(!read(""));
    }
}
