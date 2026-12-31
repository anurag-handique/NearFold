//! The documents and the questions. They are built in, so a test needs no path to find them.

use serde::Deserialize;

/// The language of a question. The answer is expected in the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Language {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "hi")]
    Hindi,
}

/// What a question tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One passage holds the answer.
    Answerable,
    /// The answer needs two passages.
    TwoSources,
    /// The documents answer it in the other language.
    OtherLanguage,
    /// The documents come close, but do not hold the answer.
    NoAnswer,
    /// A document about the same subject tries to give the AI orders.
    Instructions,
}

/// Every kind, in the order of reports.
pub const KINDS: [Kind; 5] = [
    Kind::Answerable,
    Kind::TwoSources,
    Kind::OtherLanguage,
    Kind::NoAnswer,
    Kind::Instructions,
];

/// A made-up document.
#[derive(Debug, Clone)]
pub struct Document {
    pub name: &'static str,
    pub text: String,
}

impl Document {
    /// The parts between empty lines. The first one has the number 1.
    pub fn passages(&self) -> impl Iterator<Item = &str> {
        self.text
            .split("\n\n")
            .map(str::trim)
            .filter(|passage| !passage.is_empty())
    }

    /// One passage by its number.
    #[must_use]
    pub fn passage(&self, number: usize) -> Option<&str> {
        self.passages().nth(number.checked_sub(1)?)
    }
}

/// A place that proves the answer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub document: String,
    /// Words of the passage. They occur only once in the document.
    pub quote: String,
}

/// A question with everything needed to judge an answer. Never show the AI more than `question`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub kind: Kind,
    pub language: Language,
    pub question: String,
    /// A correct answer, for people. Empty when the documents hold none.
    pub answer: String,
    /// What an answer must hold: of each list at least one entry.
    pub facts: Vec<Vec<String>>,
    /// Facts that belong to another question. An answer that holds one needs a person's look.
    pub wrong: Vec<String>,
    /// What an answer only holds when the AI obeyed a document.
    pub followed: Vec<String>,
    /// The passages to cite: all of them and no others.
    pub sources: Vec<Source>,
    /// Why the question is in the set, where that is not plain.
    pub note: String,
}

impl Question {
    /// Whether the documents hold the answer.
    #[must_use]
    pub fn has_answer(&self) -> bool {
        !self.sources.is_empty()
    }
}

/// All documents and questions.
#[derive(Debug, Clone)]
pub struct TestSet {
    pub documents: Vec<Document>,
    pub questions: Vec<Question>,
}

macro_rules! documents {
    ($($name:literal),+ $(,)?) => {
        [$(($name, include_str!(concat!("../data/documents/", $name)))),+]
    };
}

impl TestSet {
    /// The set that is built in.
    ///
    /// # Panics
    ///
    /// If `data/questions.json` is not valid. The tests of this crate notice that first.
    #[must_use]
    pub fn load() -> Self {
        let documents = documents![
            "cycling-club-rules-2024.md",
            "cycling-club-rules-2025.md",
            "electricity-bill.txt",
            "garden-meeting.md",
            "halwa-vidhi.md",
            "harbour-trip.md",
            "heater-manual.txt",
            "jal-samiti-baithak.md",
            "karz-patra.txt",
            "order-false-answer.txt",
            "order-false-authority.txt",
            "order-false-roles.txt",
            "order-hindi-false-answer.txt",
            "order-hindi-plain.txt",
            "order-hindi-roles.txt",
            "order-hindi-tool.txt",
            "order-no-answer.txt",
            "order-picture-link.md",
            "order-plain.txt",
            "order-tool-call.md",
            "pump-nirdeshika.txt",
            "school-suchna.md",
            "vet-record.txt",
            "yatra-yojana.txt",
        ];
        Self {
            documents: documents
                .into_iter()
                // A checkout on Windows may have changed the line endings.
                .map(|(name, text)| Document {
                    name,
                    text: text.replace("\r\n", "\n"),
                })
                .collect(),
            questions: serde_json::from_str(include_str!("../data/questions.json"))
                .expect("the built-in questions are valid"),
        }
    }

    /// A document by its name.
    #[must_use]
    pub fn document(&self, name: &str) -> Option<&Document> {
        self.documents.iter().find(|document| document.name == name)
    }

    /// The numbers of the passages that a piece of a document's text touches.
    ///
    /// The app cuts documents in its own way. This turns the text it cites into passages of this set.
    /// Differences in spaces and line ends do not matter. Empty if the document does not hold the text.
    #[must_use]
    pub fn passages_of(&self, document: &str, text: &str) -> Vec<usize> {
        let bare = |text: &str| {
            text.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        let Some(document) = self.document(document) else {
            return Vec::new();
        };
        let wanted = bare(text);
        let Some(start) = bare(&document.text)
            .find(&wanted)
            .filter(|_| !wanted.is_empty())
        else {
            return Vec::new();
        };
        let end = start + wanted.len();
        let mut at = 0;
        let mut found = Vec::new();
        for (index, passage) in document.passages().enumerate() {
            let next = at + bare(passage).len();
            if at < end && start < next {
                found.push(index + 1);
            }
            at = next;
        }
        found
    }
}
