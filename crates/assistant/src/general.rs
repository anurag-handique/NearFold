//! General knowledge, for a question that the person's documents do not answer.
//!
//! There is no source to check such an answer against, so the app shows it apart, says that it is not from the files
//! and that it may be wrong. Three kinds of question never get one: about the person's own things, about what the
//! documents speak of, and about what changes from day to day. A small model would make something up.

use std::sync::atomic::AtomicBool;

use nearfold_model_runner::{Message, Question, Role};
use serde::Deserialize;
use serde_json::json;

use crate::pick::{search_words, shared};
use crate::preferences::Preferences;
use crate::{Error, Model, Passage, text};

/// Words that make a question one about the person.
const OWN: &[&str] = &[
    "my",
    "mine",
    "our",
    "ours",
    "me",
    "us",
    "we",
    "मेरा",
    "मेरी",
    "मेरे",
    "मुझे",
    "मुझको",
    "हमारा",
    "हमारी",
    "हमारे",
    "हमें",
    "mera",
    "meri",
    "mere",
    "mujhe",
    "hamara",
    "hamari",
    "hamare",
    "humara",
];

/// Words of questions that only somebody who is online, or has a clock, can answer.
const CHANGING: &[&str] = &[
    "today",
    "tonight",
    "tomorrow",
    "yesterday",
    "now",
    "currently",
    "latest",
    "recent",
    "newest",
    "weather",
    "forecast",
    "news",
    "price",
    "prices",
    "score",
    "stock",
    "president",
    "minister",
    "ceo",
    "आज",
    "कल",
    "अभी",
    "मौसम",
    "ताज़ा",
    "समाचार",
    "ख़बर",
    "कीमत",
    "क़ीमत",
    "भाव",
    "प्रधानमंत्री",
    "मुख्यमंत्री",
    "राष्ट्रपति",
    "aaj",
    "abhi",
    "mausam",
    "khabar",
];

/// Why a question gets no general answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// About the person or their documents.
    ForDocuments,
    /// About what changes, which the app cannot know.
    Changing,
}

/// Whether the model may be asked without the documents.
pub(crate) fn kept(question: &str, passages: &[Passage]) -> Option<Kept> {
    let has = |list: &[&str]| {
        text::words(question).any(|(_, word)| {
            list.iter()
                .any(|one| text::words(one).any(|(_, plain)| plain == word))
        })
    };
    // "E4" or "X200" names something of one maker, which a manual may explain and nobody should guess.
    let code = text::words(question).any(|(_, word)| {
        word.contains(|c: char| c.is_alphabetic()) && word.contains(|c: char| c.is_ascii_digit())
    });
    if code || has(OWN) {
        return Some(Kept::ForDocuments);
    }
    // A document that speaks of half of what is asked is about it, and then it has the last word.
    let wanted = search_words(question);
    let close = |passage: &Passage| {
        let found = shared(&wanted, passage);
        found >= 2 && found * 2 >= wanted.len()
    };
    if passages.iter().any(close) {
        return Some(Kept::ForDocuments);
    }
    has(CHANGING).then_some(Kept::Changing)
}

/// Anything else is not a reply.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Form {
    answer: String,
    known: bool,
}

/// What the model knows by itself, or `None` if it does not say that it knows.
pub(crate) fn answer(
    model: &mut impl Model,
    question: &str,
    preferences: &Preferences,
    cancel: &AtomicBool,
) -> Result<Option<String>, Error> {
    let (length, most_chars, max_tokens) = preferences.style.limits();
    let system = format!(
        "You answer general knowledge questions. You cannot see files, the internet, today's date or anything about \
         the person. Set known to true only if you are sure of the answer. Set known to false and leave answer empty \
         if you are not sure, if it depends on a particular person, home, company or document, or on recent events, \
         or if it is not a question. Never guess. Answer in {length} in the same language as the question."
    );
    let reply = model.answer(
        &Question {
            messages: vec![
                Message {
                    role: Role::System,
                    text: system,
                },
                Message {
                    role: Role::User,
                    text: format!(
                        "Question: {}\nReply as JSON with answer, known.",
                        text::guard(question)
                    ),
                },
            ],
            max_tokens,
            schema: Some(json!({
                "type": "object",
                "properties": {
                    "answer": { "type": "string", "maxLength": most_chars },
                    "known": { "type": "boolean" },
                },
                "required": ["answer", "known"],
                "additionalProperties": false,
            })),
        },
        cancel,
    )?;
    let form = reply
        .complete
        .then(|| serde_json::from_str::<Form>(&reply.text).ok())
        .flatten();
    Ok(form.filter(|form| form.known).and_then(|form| {
        let (answer, _) = text::take_marks(&text::clean(&form.answer));
        // A small model sometimes begins with a stray bracket.
        let answer = answer
            .trim_start_matches([')', ']', '}', ':', ',', ' '])
            .to_owned();
        let lower = answer.to_lowercase();
        // No place to go to: the model could only make it up.
        let link = lower.contains("://") || lower.contains("www.");
        (answer.chars().any(char::is_alphanumeric) && !link).then_some(answer)
    }))
}
