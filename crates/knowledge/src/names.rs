//! People, found by a title such as "Mr." or a label such as "Tenant:". Other names are not found, because
//! fixed rules cannot tell a person from a place or a product.

use crate::facts::How;
use crate::{Span, words};

const TITLES: &[&str] = &[
    "mr",
    "mrs",
    "ms",
    "dr",
    "prof",
    "shri",
    "smt",
    "श्री",
    "श्रीमती",
    "सुश्री",
    "डॉ",
    "प्रो",
];

/// Labels with a colon behind them.
const LABELS: &[&[&str]] = &[
    &["name"],
    &["full", "name"],
    &["signed", "by"],
    &["prepared", "by"],
    &["approved", "by"],
    &["attention"],
    &["attn"],
    &["contact", "person"],
    &["author"],
    &["tenant"],
    &["landlord"],
    &["employee"],
    &["employee", "name"],
    &["applicant"],
    &["applicant", "name"],
    &["patient"],
    &["patient", "name"],
    &["student"],
    &["student", "name"],
    &["customer", "name"],
    &["नाम"],
];

/// Hindi words that end a name after a title.
const HINDI_ENDS: &[&str] = &[
    "ने",
    "को",
    "का",
    "की",
    "के",
    "से",
    "में",
    "पर",
    "और",
    "एवं",
    "तथा",
    "द्वारा",
    "पुत्र",
    "पुत्री",
    "पत्नी",
    "निवासी",
    "जी",
    "हैं",
    "है",
];

/// Words that are written with a capital letter but are not part of a name.
const NOT_NAMES: &[&str] = &[
    "and",
    "or",
    "the",
    "of",
    "date",
    "address",
    "phone",
    "mobile",
    "email",
    "age",
    "sex",
    "gender",
    "pan",
    "id",
    "no",
    "signature",
    "not",
    "applicable",
    "yes",
    "none",
    "nil",
    "na",
];

const MOST_WORDS: usize = 4;

pub(crate) struct Person {
    pub span: Span,
    pub how: How,
    pub sure: bool,
}

pub(crate) fn find(text: &str, mut found: impl FnMut(Person) -> bool) {
    let mut words = words::spans(text, words::whole(text)).peekable();
    let mut recent: [Option<Span>; 3] = [None; 3];
    while let Some(word) = words.next() {
        let written = &text[word.range()];
        let after = &text[word.end..];
        let mut person = None;
        if is_title(written) {
            let gap = after.len() - after.trim_start_matches(['.', ' ']).len();
            person = name_at(text, word.end + gap).map(|(span, count)| Person {
                span,
                how: How::Title,
                // "12 Palm Dr New Delhi" is a street.
                sure: count > 1
                    && !recent[2].is_some_and(|before| {
                        text[before.range()].starts_with(char::is_uppercase)
                            && text[before.end..word.start].trim_matches(' ').is_empty()
                    }),
            });
        } else if after.trim_start_matches(' ').starts_with(':') && is_label(text, &recent, word) {
            let gap = after.len() - after.trim_start_matches([':', ' ', '\t']).len();
            let at = word.end + gap;
            let first = words::spans(
                text,
                Span {
                    start: at,
                    end: text.len(),
                },
            )
            .next();
            // "Name: Dr. Rao" is found by its title.
            if !first.is_some_and(|first| first.start == at && is_title(&text[first.range()])) {
                person = name_at(text, at).map(|(span, _)| Person {
                    span,
                    how: How::Label,
                    sure: false,
                });
            }
        }
        recent = [recent[1], recent[2], Some(word)];
        if let Some(person) = person {
            let end = person.span.end;
            if !found(person) {
                return;
            }
            while words.next_if(|word| word.start < end).is_some() {}
        }
    }
}

fn is_title(word: &str) -> bool {
    // "MS" is more often a product or a degree.
    word != "MS" && word.len() <= 24 && TITLES.contains(&word.to_lowercase().as_str())
}

/// A label stands at the start of a line or after a sign, so "The company name:" is none.
fn is_label(text: &str, recent: &[Option<Span>; 3], word: Span) -> bool {
    LABELS.iter().any(|label| {
        let mut start = word.start;
        let Some((last, before)) = label.split_last() else {
            return false;
        };
        let same = |span: Span, label: &str| text[span.range()].to_lowercase() == label;
        same(word, last)
            && before
                .iter()
                .rev()
                .zip(recent.iter().rev())
                .all(|(label, span)| {
                    span.is_some_and(|span| {
                        let fits =
                            same(span, label) && text[span.end..start].trim_matches(' ').is_empty();
                        start = span.start;
                        fits
                    })
                })
            && !text[..start]
                .trim_end_matches(' ')
                .ends_with(words::in_word)
    })
}

/// The name that starts here, with the number of its words.
fn name_at(text: &str, start: usize) -> Option<(Span, usize)> {
    let mut end = start;
    let mut count = 0;
    let within = Span {
        start,
        end: text.len(),
    };
    for word in words::spans(text, within).take(MOST_WORDS) {
        let between = &text[end..word.start];
        // "A. P. Rao", but not a new sentence after a full word.
        let initial = count > 0
            && text[..end]
                .chars()
                .rev()
                .nth(1)
                .is_none_or(|l| !words::in_word(l));
        let joined = if count == 0 {
            between.is_empty()
        } else {
            matches!(between, " " | "  ") || initial && matches!(between, "." | ". ")
        };
        let written = &text[word.range()];
        let lower = written.to_lowercase();
        let is_name = written.chars().all(|letter| !letter.is_numeric())
            && match written.chars().next() {
                Some('\u{900}'..='\u{97f}') => !HINDI_ENDS.contains(&written),
                Some(first) => first.is_uppercase() && !NOT_NAMES.contains(&lower.as_str()),
                None => false,
            };
        // The next label of a form, as in "Name: Asha Rao Father: ..."
        let is_label = text[word.end..].trim_start_matches(' ').starts_with(':');
        if !joined || !is_name || is_label {
            break;
        }
        end = word.end;
        count += 1;
    }
    // One letter alone is no name.
    (count > 0 && text[start..end].chars().nth(1).is_some()).then_some((Span { start, end }, count))
}
