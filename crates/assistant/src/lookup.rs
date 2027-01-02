//! Questions that the index answers by itself, at once and without a model: the newest file of a kind, and the dates
//! that come up. Only a question of which every word is understood counts; all others go to the model.

use crate::text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// The file that was changed last.
    Newest {
        /// Words of its name, or none for any file.
        words: Vec<String>,
        /// Its type, without the dot, or none for any type.
        extensions: &'static [&'static str],
    },
    /// What is due, ends or renews next.
    ComingUp,
}

/// Words that do not change what is meant.
const PLAIN: &[&str] = &[
    "a", "can", "could", "find", "get", "give", "i", "is", "me", "my", "of", "open", "our",
    "please", "s", "see", "show", "tell", "the", "was", "what", "whats", "where", "which", "you",
];

const NEWEST: &[&str] = &["latest", "newest", "recent"];

/// What people call their papers. The word is looked for in names.
const PAPERS: &[&str] = &[
    "agreement",
    "bill",
    "certificate",
    "contract",
    "invoice",
    "lease",
    "letter",
    "order",
    "payslip",
    "policy",
    "quote",
    "receipt",
    "report",
    "resume",
    "statement",
    "ticket",
];

const TYPES: &[(&str, &[&str])] = &[
    ("file", &[]),
    (
        "document",
        &["pdf", "docx", "doc", "odt", "rtf", "txt", "md"],
    ),
    ("pdf", &["pdf"]),
    ("photo", &["jpg", "jpeg", "png", "heic", "webp"]),
    ("picture", &["jpg", "jpeg", "png", "heic", "webp"]),
    ("image", &["jpg", "jpeg", "png", "heic", "webp"]),
    ("video", &["mp4", "mov", "mkv", "avi", "webm"]),
    ("spreadsheet", &["xlsx", "xls", "ods", "csv"]),
    ("presentation", &["pptx", "ppt", "odp"]),
];

const COMING: &[&str] = &[
    "deadline",
    "deadlines",
    "due",
    "expire",
    "expires",
    "expiring",
    "renew",
    "renewal",
    "renewals",
    "renews",
    "upcoming",
];
const AROUND_DATES: &[&str] = &[
    "any",
    "anything",
    "are",
    "bill",
    "bills",
    "coming",
    "date",
    "dates",
    "do",
    "document",
    "documents",
    "files",
    "have",
    "month",
    "next",
    "payment",
    "payments",
    "soon",
    "there",
    "this",
    "to",
    "up",
    "week",
    "when",
];

fn one(word: &str) -> &str {
    word.strip_suffix('s').unwrap_or(word)
}

/// Reads a question, typed or spoken. `None` is the usual case.
#[must_use]
pub fn lookup(question: &str) -> Option<Lookup> {
    let words: Vec<String> = text::words(question)
        .map(|(_, word)| word)
        .filter(|word| !PLAIN.contains(&word.as_str()))
        .collect();
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let only = |lists: [&[&str]; 2]| {
        words
            .iter()
            .all(|word| lists.iter().any(|list| list.contains(&word.as_str())))
    };
    let both = |first: &str, second: &[&str]| words.iter().any(|word| word == first) && has(second);
    if (has(COMING) || both("next", &["payment", "bill"]) || both("coming", &["up"]))
        && only([COMING, AROUND_DATES])
    {
        return Some(Lookup::ComingUp);
    }
    // "My last invoice" is the newest one, but "my last name" is not a file.
    let (newest, subject): (Vec<&str>, Vec<&str>) = words
        .iter()
        .map(String::as_str)
        .filter(|word| *word != "most")
        .partition(|word| NEWEST.contains(word) || *word == "last");
    if newest.is_empty() {
        return None;
    }
    let mut names = Vec::new();
    let mut extensions: &'static [&'static str] = &[];
    for word in &subject {
        if let Some((_, ends)) = TYPES.iter().find(|(name, _)| *name == one(word)) {
            extensions = ends;
        } else if PAPERS.contains(&one(word)) {
            names.push(one(word).to_owned());
        } else {
            return None;
        }
    }
    (!subject.is_empty()).then_some(Lookup::Newest {
        words: names,
        extensions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_file_of_a_kind() {
        let invoice = Some(Lookup::Newest {
            words: vec!["invoice".into()],
            extensions: &[],
        });
        for question in [
            "What is my latest invoice?",
            "latest invoice",
            "Show me the most recent invoices",
            "what's my last invoice",
            "Find the newest invoice file",
        ] {
            assert_eq!(lookup(question), invoice, "{question}");
        }
        assert_eq!(
            lookup("open my latest PDF"),
            Some(Lookup::Newest {
                words: Vec::new(),
                extensions: &["pdf"]
            })
        );
    }

    #[test]
    fn the_dates_that_come_up() {
        for question in [
            "What is due this week?",
            "When is my next payment?",
            "what's coming up",
            "Which documents expire soon?",
            "Show me upcoming deadlines",
        ] {
            assert_eq!(lookup(question), Some(Lookup::ComingUp), "{question}");
        }
    }

    #[test]
    fn everything_else_goes_to_the_model() {
        for question in [
            "How much is the latest invoice?",
            "What is my last name?",
            "latest news",
            "When is the rent due?",
            "What is the latest date to cancel?",
            "When does my passport expire?",
            "latest",
            "",
        ] {
            assert_eq!(lookup(question), None, "{question}");
        }
    }
}
