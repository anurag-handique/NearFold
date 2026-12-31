//! What a date stands for, from the words around it.

use crate::{Span, words};

/// What a date is likely to stand for. The words beside it decide, so show the source with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Meaning {
    /// Something has to be done by then.
    Due,
    /// Something ends or is no longer valid.
    Ends,
    Renews,
    Starts,
    /// The date of the document or of something it names.
    Issued,
    Signed,
    /// Paid, received or delivered.
    Settled,
    /// A date of birth. Private: it is not on the timeline unless every date is asked for.
    Birth,
}

impl Meaning {
    /// Whether a person may want to be reminded of it.
    pub fn is_deadline(self) -> bool {
        matches!(self, Self::Due | Self::Ends | Self::Renews)
    }
}

use Meaning::{Birth, Due, Ends, Issued, Renews, Settled, Signed, Starts};

/// Words before a date, or after the last date of a line.
const NEAR: &[(&[&str], Meaning)] = &[
    (&["due"], Due),
    (&["due", "date"], Due),
    (&["due", "on"], Due),
    (&["due", "by"], Due),
    (&["last", "date"], Due),
    (&["last", "day"], Due),
    (&["closing", "date"], Due),
    (&["deadline"], Due),
    (&["pay", "by"], Due),
    (&["submit", "by"], Due),
    (&["अंतिम", "तिथि"], Due),
    (&["अंतिम", "तारीख"], Due),
    (&["देय", "तिथि"], Due),
    (&["नियत", "तिथि"], Due),
    (&["expires"], Ends),
    (&["expire"], Ends),
    (&["expired"], Ends),
    (&["expiry"], Ends),
    (&["expiry", "date"], Ends),
    (&["expiration"], Ends),
    (&["expiration", "date"], Ends),
    (&["exp", "date"], Ends),
    (&["ends"], Ends),
    (&["end", "date"], Ends),
    (&["terminates"], Ends),
    (&["valid", "until"], Ends),
    (&["valid", "till"], Ends),
    (&["valid", "upto"], Ends),
    (&["valid", "up", "to"], Ends),
    (&["valid", "through"], Ends),
    (&["valid", "thru"], Ends),
    (&["use", "by"], Ends),
    (&["best", "before"], Ends),
    (&["समाप्ति"], Ends),
    (&["समाप्ति", "तिथि"], Ends),
    (&["renew"], Renews),
    (&["renews"], Renews),
    (&["renewal"], Renews),
    (&["renewal", "date"], Renews),
    (&["नवीनीकरण"], Renews),
    (&["नवीनीकरण", "तिथि"], Renews),
    (&["start", "date"], Starts),
    (&["starts"], Starts),
    (&["starting"], Starts),
    (&["begins"], Starts),
    (&["commences"], Starts),
    (&["commencing"], Starts),
    (&["commencement", "date"], Starts),
    (&["effective"], Starts),
    (&["effective", "date"], Starts),
    (&["with", "effect", "from"], Starts),
    (&["w", "e", "f"], Starts),
    (&["wef"], Starts),
    (&["valid", "from"], Starts),
    (&["issued"], Issued),
    (&["issue", "date"], Issued),
    (&["date", "of", "issue"], Issued),
    (&["invoice", "date"], Issued),
    (&["bill", "date"], Issued),
    (&["receipt", "date"], Issued),
    (&["order", "date"], Issued),
    (&["statement", "date"], Issued),
    (&["report", "date"], Issued),
    (&["dated"], Issued),
    (&["जारी"], Issued),
    (&["signed"], Signed),
    (&["executed"], Signed),
    (&["हस्ताक्षरित"], Signed),
    (&["paid"], Settled),
    (&["payment", "date"], Settled),
    (&["received"], Settled),
    (&["delivered"], Settled),
    (&["delivery", "date"], Settled),
    (&["भुगतान"], Settled),
    (&["birth"], Birth),
    (&["born"], Birth),
    (&["dob"], Birth),
    (&["d", "o", "b"], Birth),
    (&["जन्म"], Birth),
    (&["जन्म", "तिथि"], Birth),
    (&["जन्मतिथि"], Birth),
];

/// Only directly before a date.
const DIRECTLY_BEFORE: &[(&[&str], Meaning)] = &[
    (&["by"], Due),
    (&["on", "or", "before"], Due),
    (&["no", "later", "than"], Due),
    (&["not", "later", "than"], Due),
    (&["until"], Ends),
    (&["till"], Ends),
    (&["upto"], Ends),
];

/// Words between a cue and the date after it, as in "expires at midnight on the 31st".
const GAP_BEFORE: usize = 4;
/// Words between a date and the cue after it, as in "is the last date".
const GAP_AFTER: usize = 3;

/// The meaning of a date from the words between the date before it, or the start of the line, and itself.
/// `last` has the words after it, if no other date follows in the line.
pub(crate) fn meaning(
    before: &[String],
    previous: Option<Option<Meaning>>,
    last: Option<&[String]>,
) -> Option<Meaning> {
    if let Some((_, meaning)) = longest(DIRECTLY_BEFORE, |cue| ends_with(before, cue)) {
        return Some(meaning);
    }
    // "15 मार्च तक" is by 15 March.
    if last
        .and_then(<[String]>::first)
        .is_some_and(|word| word == "तक")
    {
        return Some(Due);
    }
    // "Valid from 1 April 2025 to 31 March 2026"
    if previous == Some(Some(Starts))
        && before
            .iter()
            .all(|word| matches!(word.as_str(), "to" | "and" | "से"))
    {
        return Some(Ends);
    }
    for gap in 0..=GAP_BEFORE.min(before.len()) {
        let words = &before[..before.len() - gap];
        if let Some((cue, meaning)) = longest(NEAR, |cue| ends_with(words, cue)) {
            // "due to rain on 5 March"
            let because =
                cue == ["due"] && before.get(words.len()).is_some_and(|word| word == "to");
            return (!because).then_some(meaning);
        }
    }
    // "Date: 5 March 2026" alone at the start of a line.
    if matches!(before, [word] if matches!(word.as_str(), "date" | "दिनांक" | "तिथि"))
    {
        return Some(Issued);
    }
    let after = last?;
    (0..=GAP_AFTER.min(after.len())).find_map(|gap| {
        longest(NEAR, |cue| {
            after[gap..].len() >= cue.len() && after[gap..].iter().zip(cue).all(|(a, b)| a == b)
        })
        .map(|(_, meaning)| meaning)
    })
}

type Cue = (&'static [&'static str], Meaning);

fn longest(cues: &[Cue], fits: impl Fn(&[&str]) -> bool) -> Option<Cue> {
    cues.iter()
        .filter(|(cue, _)| fits(cue))
        .max_by_key(|(cue, _)| cue.len())
        .copied()
}

fn ends_with(words: &[String], cue: &[&str]) -> bool {
    words.len() >= cue.len()
        && words[words.len() - cue.len()..]
            .iter()
            .zip(cue)
            .all(|(a, b)| a == b)
}

/// Looked at on each side of a date.
const REACH: usize = 300;

/// The sentence or line around a date, without spaces at its ends.
pub(crate) fn line(text: &str, date: Span) -> Span {
    let from = text.floor_char_boundary(date.start.saturating_sub(REACH));
    let to = text.ceil_char_boundary((date.end + REACH).min(text.len()));
    let start = ends(&text[from..date.start])
        .last()
        .map_or(from, |end| from + end);
    // The date itself is looked at too, because a full stop needs the word before it.
    let end = ends(&text[date.start..to])
        .map(|end| date.start + end)
        .find(|end| *end > date.end)
        .unwrap_or(to);
    let line = &text[start..end];
    Span {
        start: start + (line.len() - line.trim_start().len()),
        end: end - (line.len() - line.trim_end().len()),
    }
}

/// Where sentences and lines end. A full stop counts only after a word of three letters or more and before
/// a space and a capital letter, so that "Rs. 500", "No. 7" and "A. Rao" are not cut.
fn ends(text: &str) -> impl DoubleEndedIterator<Item = usize> + '_ {
    text.char_indices().filter_map(|(at, letter)| {
        let after = at + letter.len_utf8();
        let is_end = match letter {
            '\n' | '\r' | '।' | ';' => true,
            '.' | '?' | '!' => {
                let rest = &text[after..];
                let next = rest.trim_start_matches([' ', '\t']);
                let word = text[..at]
                    .chars()
                    .rev()
                    .take(3)
                    .filter(|letter| words::in_word(*letter))
                    .count();
                next.len() < rest.len() && next.starts_with(char::is_uppercase) && word == 3
            }
            _ => false,
        };
        is_end.then_some(after)
    })
}
