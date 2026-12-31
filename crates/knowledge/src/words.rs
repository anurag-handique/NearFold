//! Words of a text, for comparing them with word lists.

use crate::Span;

/// Signs that belong to a word but do not count as letters by themselves, mostly in Hindi, are included.
pub(crate) fn in_word(letter: char) -> bool {
    letter.is_alphanumeric()
        || matches!(letter, '\u{300}'..='\u{36f}' | '\u{900}'..='\u{963}' | '\u{200c}' | '\u{200d}')
}

/// The places of the words between two places of a text.
pub(crate) fn spans(text: &str, within: Span) -> impl Iterator<Item = Span> + '_ {
    let mut at = within.start;
    std::iter::from_fn(move || {
        let rest = &text[at..within.end];
        let start = at + rest.find(in_word)?;
        let rest = &text[start..within.end];
        let end = start + rest.find(|letter| !in_word(letter)).unwrap_or(rest.len());
        at = end;
        Some(Span { start, end })
    })
}

pub(crate) fn whole(text: &str) -> Span {
    Span {
        start: 0,
        end: text.len(),
    }
}

/// In lower case.
pub(crate) fn list(text: &str) -> Vec<String> {
    spans(text, whole(text))
        .map(|span| text[span.range()].to_lowercase())
        .collect()
}

/// The same on every computer and in every version, because results are stored.
pub(crate) fn hash(parts: &[&str]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}
