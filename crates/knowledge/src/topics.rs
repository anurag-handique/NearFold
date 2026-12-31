//! Topics: pairs of words that a document repeats. A rough guess, so it is never sure.

use crate::{Passage, Source, Span, words};
use std::collections::HashMap;

/// Kept for each document, the most repeated first.
const KEEP: usize = 12;
/// Different pairs that are counted. A document that has more is not one text about a few topics.
const PAIRS: usize = 200_000;

/// Words that say nothing about a topic. In alphabetical order.
const COMMON: &[&str] = &[
    "about",
    "above",
    "after",
    "again",
    "all",
    "also",
    "amount",
    "and",
    "any",
    "are",
    "back",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "can",
    "cannot",
    "could",
    "date",
    "day",
    "days",
    "did",
    "does",
    "done",
    "each",
    "either",
    "etc",
    "even",
    "every",
    "few",
    "first",
    "for",
    "from",
    "had",
    "has",
    "have",
    "her",
    "here",
    "his",
    "how",
    "into",
    "its",
    "just",
    "last",
    "let",
    "made",
    "make",
    "many",
    "may",
    "more",
    "most",
    "much",
    "must",
    "name",
    "new",
    "next",
    "nor",
    "not",
    "now",
    "number",
    "off",
    "once",
    "one",
    "only",
    "onto",
    "other",
    "our",
    "out",
    "over",
    "own",
    "page",
    "per",
    "please",
    "same",
    "she",
    "should",
    "some",
    "such",
    "than",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "too",
    "total",
    "two",
    "under",
    "until",
    "upon",
    "use",
    "used",
    "very",
    "was",
    "way",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "within",
    "without",
    "would",
    "you",
    "your",
    "अपने",
    "आदि",
    "इस",
    "इसके",
    "उनके",
    "उस",
    "उसके",
    "एक",
    "एवं",
    "और",
    "कर",
    "करना",
    "करने",
    "कि",
    "किया",
    "किसी",
    "कुछ",
    "के",
    "को",
    "कोई",
    "गई",
    "गया",
    "जब",
    "जो",
    "तक",
    "तथा",
    "तो",
    "था",
    "थी",
    "थे",
    "दिनांक",
    "द्वारा",
    "नहीं",
    "ने",
    "पर",
    "भी",
    "में",
    "यदि",
    "यह",
    "या",
    "ये",
    "लिए",
    "वह",
    "वाले",
    "वे",
    "सभी",
    "साथ",
    "से",
    "हम",
    "ही",
    "हुआ",
    "हुई",
    "हुए",
    "है",
    "हैं",
    "हो",
    "होगा",
    "होगी",
    "होने",
];

pub(crate) struct Topic {
    pub key: String,
    pub count: u32,
    pub source: Source,
}

fn carries_meaning(word: &str) -> bool {
    word.chars().count() >= 3
        && word.chars().all(|letter| !letter.is_numeric())
        && !COMMON.contains(&word)
}

/// `step` is asked for every word and stops the work with an error. `taken` places belong to names.
pub(crate) fn find<E>(
    file: i64,
    passages: &[Passage<'_>],
    taken: &[Vec<Span>],
    mut step: impl FnMut() -> Result<(), E>,
) -> Result<Vec<Topic>, E> {
    let mut pairs: HashMap<String, (u32, Source)> = HashMap::new();
    for (passage, taken) in passages.iter().zip(taken) {
        let text = passage.text;
        let mut taken = taken.iter().peekable();
        let mut last: Option<(String, Span)> = None;
        for span in words::spans(text, words::whole(text)) {
            step()?;
            while taken.next_if(|name| name.end <= span.start).is_some() {}
            let in_name = taken.peek().is_some_and(|name| name.start < span.end);
            // Longer than any word that a person writes.
            let word = (!in_name && span.end - span.start <= 120)
                .then(|| text[span.range()].to_lowercase())
                .filter(|word| carries_meaning(word));
            let Some(word) = word else {
                last = None;
                continue;
            };
            if let Some((before, from)) = &last
                && text[from.end..span.start]
                    .chars()
                    .all(|letter| letter == ' ')
                && *before != word
            {
                let key = format!("{before} {word}");
                let source = Source {
                    file,
                    passage: passage.id,
                    span: Span {
                        start: from.start,
                        end: span.end,
                    },
                };
                if let Some((count, _)) = pairs.get_mut(&key) {
                    *count = count.saturating_add(1);
                } else if pairs.len() < PAIRS {
                    pairs.insert(key, (1, source));
                }
            }
            last = Some((word, span));
        }
    }
    let mut topics: Vec<Topic> = pairs
        .into_iter()
        .filter(|(_, (count, _))| *count > 1)
        .map(|(key, (count, source))| Topic { key, count, source })
        .collect();
    topics.sort_by(|one, other| {
        other
            .count
            .cmp(&one.count)
            .then_with(|| one.key.cmp(&other.key))
    });
    topics.truncate(KEEP);
    Ok(topics)
}
