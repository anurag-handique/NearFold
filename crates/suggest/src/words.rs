//! Reads the words of a text, so that they can be compared.

use nearfold_fields::Span;

pub struct Word {
    pub span: Span,
    /// In small letters, without apostrophes.
    pub key: String,
}

pub fn words(text: &str) -> Vec<Word> {
    let mut all: Vec<Word> = Vec::new();
    let mut start = None;
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let inside = is_letter(letter)
            || (start.is_some()
                && matches!(letter, '\'' | '’' | '\u{200c}' | '\u{200d}')
                && next.is_some_and(is_letter));
        if inside {
            start.get_or_insert(at);
        }
        let end = at + letter.len_utf8();
        if let Some(first) = start
            && (!inside || next.is_none())
        {
            let end = if inside { end } else { at };
            all.push(Word {
                span: Span { start: first, end },
                key: key(&text[first..end]),
            });
            start = None;
        }
    }
    all
}

/// Letters, digits, and the signs that are part of a letter, such as the Hindi virama.
fn is_letter(letter: char) -> bool {
    letter.is_alphanumeric()
        || matches!(letter, '\u{300}'..='\u{36f}' | '\u{93c}' | '\u{94d}' | '\u{951}'..='\u{954}')
}

pub fn key(word: &str) -> String {
    word.replace(['\'', '’'], "").to_lowercase()
}

/// The same word, or its plural with "s".
pub fn same(one: &str, other: &str) -> bool {
    one == other || one.strip_suffix('s') == Some(other) || other.strip_suffix('s') == Some(one)
}

/// Where a phrase stands, given as words in small letters with one space between them.
pub fn find_phrase(words: &[Word], phrase: &str) -> Option<Span> {
    let parts: Vec<&str> = phrase.split(' ').collect();
    words
        .windows(parts.len())
        .find(|window| {
            window
                .iter()
                .zip(&parts)
                .all(|(word, part)| same(&word.key, part))
        })
        .map(|window| Span {
            start: window[0].span.start,
            end: window[parts.len() - 1].span.end,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_their_place_and_hindi_letters_stay_together() {
        let text = "Tom's  “lease”, प्रमाण पत्र।";
        let found: Vec<&str> = words(text)
            .iter()
            .map(|word| &text[word.span.range()])
            .collect();
        assert_eq!(found, ["Tom's", "lease", "प्रमाण", "पत्र"]);
        assert_eq!(words("it' x")[0].key, "it");
        let span = find_phrase(&words(text), "प्रमाण पत्र").unwrap();
        assert_eq!(&text[span.range()], "प्रमाण पत्र");
        assert!(find_phrase(&words("Two invoices"), "invoice").is_some());
        assert!(find_phrase(&words("release"), "lease").is_none());
        assert!(find_phrase(&[], "lease").is_none());
    }
}
