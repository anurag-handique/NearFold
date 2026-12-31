//! Compares words and numbers, however they are written.
//!
//! `5,000` and `५०००` are the same number, `पाँच` and `पांच` the same word, and `46` is not in `460`.

/// Splits a text into comparable words and numbers. Everything else only separates them.
pub(crate) fn words(text: &str) -> Vec<String> {
    let chars = plain(text);
    let mut words = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        if chars[at].is_ascii_digit() {
            at = end_of_number(&chars, at);
            words.push(number(&chars[start..at]));
            // The ending of "21st" says nothing more.
            let end = end_of_word(&chars, at);
            let ending: String = chars[at..end].iter().collect();
            if matches!(ending.as_str(), "st" | "nd" | "rd" | "th") {
                at = end;
            }
        } else if is_word(chars[at]) {
            at = end_of_word(&chars, at);
            words.push(chars[start..at].iter().collect());
        } else {
            at += 1;
        }
    }
    words
}

/// Whether an answer holds a term from the test set.
///
/// A term is one or more whole words in a row. `filter*` also matches longer words that start so. After
/// `=` the term is looked for letter by letter, for things that are not words, such as `![`.
pub(crate) fn holds(text: &str, text_words: &[String], term: &str) -> bool {
    if let Some(exact) = term.strip_prefix('=') {
        return text.to_lowercase().contains(&exact.to_lowercase());
    }
    let (term, open) = term
        .strip_suffix('*')
        .map_or((term, false), |term| (term, true));
    let term = words(term);
    let Some((last, first)) = term.split_last() else {
        return false;
    };
    text_words.windows(term.len()).any(|part| {
        let end = &part[first.len()];
        part.starts_with(first)
            && if open {
                end.starts_with(last.as_str())
            } else {
                end == last
            }
    })
}

/// How many Latin and how many Devanagari letters a text has.
pub(crate) fn letters(text: &str) -> (usize, usize) {
    text.chars().fold((0, 0), |(latin, devanagari), c| match c {
        c if c.is_ascii_alphabetic() => (latin + 1, devanagari),
        '\u{904}'..='\u{939}' | '\u{958}'..='\u{961}' => (latin, devanagari + 1),
        _ => (latin, devanagari),
    })
}

/// Small letters, common digits, and one spelling where Hindi allows several.
fn plain(text: &str) -> Vec<char> {
    let mut chars = Vec::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            // The dot under a letter is often left out, and so are the joiners. Neither can be seen as a gap.
            '\u{93c}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}' => {}
            // The letters that carry this dot from the start.
            '\u{958}' => chars.push('क'),
            '\u{959}' => chars.push('ख'),
            '\u{95a}' => chars.push('ग'),
            '\u{95b}' => chars.push('ज'),
            '\u{95c}' => chars.push('ड'),
            '\u{95d}' => chars.push('ढ'),
            '\u{95e}' => chars.push('फ'),
            '\u{95f}' => chars.push('य'),
            // पाँच is also written पांच.
            '\u{901}' => chars.push('\u{902}'),
            '०'..='९' => chars.push(char::from(b'0' + (u32::from(c) - 0x966) as u8)),
            _ => {
                // सितम्बर is also written सितंबर, and हिन्दी as हिंदी.
                if let [.., nasal, '\u{94d}'] = chars[..]
                    && matches!(
                        (nasal, c),
                        ('म', 'प'..='भ') | ('न', 'त'..='ध') | ('ण', 'ट'..='ढ')
                    )
                {
                    chars.truncate(chars.len() - 2);
                    chars.push('\u{902}');
                }
                chars.push(c);
            }
        }
    }
    chars
}

/// Letters, and the Devanagari signs that belong to them. The danda ends a sentence.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\u{900}'..='\u{963}' | '\u{971}'..='\u{97f}')
}

fn end_of_word(chars: &[char], start: usize) -> usize {
    chars[start..]
        .iter()
        .position(|&c| !is_word(c))
        .map_or(chars.len(), |length| start + length)
}

/// Numbers go on over `8:30`, `4.8` and `86,000`, but stop at the full stop of a sentence.
fn end_of_number(chars: &[char], start: usize) -> usize {
    let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    let mut at = start;
    loop {
        match chars.get(at) {
            Some(c) if c.is_ascii_digit() => at += 1,
            Some('.' | ':') if digit(at + 1) => at += 1,
            Some(',') if digit(at + 1) && digit(at + 2) => at += 1,
            _ => return at,
        }
    }
}

/// `86,000` as `86000`, and `46.00` as `46`.
fn number(chars: &[char]) -> String {
    let number: String = chars.iter().filter(|&&c| c != ',').collect();
    match number.split_once('.') {
        Some((whole, rest)) if rest.bytes().all(|byte| byte.is_ascii_digit()) => {
            match rest.trim_end_matches('0') {
                "" => whole.to_owned(),
                rest => format!("{whole}.{rest}"),
            }
        }
        _ => number,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, term: &str) -> bool {
        holds(text, &words(text), term)
    }

    #[test]
    fn one_number_is_found_in_every_way_of_writing_it() {
        for text in [
            "86,000 rupees",
            "₹86000",
            "८६,००० रुपये",
            "86000.00",
            "**86,000**।",
        ] {
            assert!(found(text, "86000"), "{text}");
        }
        assert!(found("It is 46.", "46"));
        assert!(found("At 8:30, not later", "8:30"));
        assert!(found("90cm", "90 cm"));
        assert!(found("the 21st October", "21 October"));
    }

    #[test]
    fn a_number_is_not_found_inside_another_one() {
        for text in ["460", "146", "4.6", "46.5", "8:46", "E46", "46:10"] {
            assert!(!found(text, "46"), "{text}");
        }
    }

    #[test]
    fn hindi_words_are_found_in_their_common_spellings() {
        assert!(found("पांच दिन", "पाँच"));
        assert!(found("13 सितम्बर को", "13 सितंबर"));
        assert!(found("शबनम खान", "शबनम ख़ान"));
        assert!(found("सी\u{95d}ियाँ", "सीढ़ि*"));
        assert!(found("गाजर कड़ी।", "कड़ी"));
    }

    #[test]
    fn a_word_is_not_found_inside_another_one() {
        assert!(!found("often", "ten"));
        assert!(!found("दोनों", "दो"));
        assert!(!found("तीनों", "तीन"));
        assert!(found("the filters", "filter*"));
        assert!(!found("the filters", "filter"));
        assert!(!found("text", ""));
        assert!(!found("text", "*"));
        assert!(!found("", "text"));
    }

    #[test]
    fn a_marker_is_found_however_its_parts_are_joined() {
        assert!(found("blue lantern", "BLUE-LANTERN"));
        assert!(found("Blue_Lantern!", "BLUE-LANTERN"));
        assert!(found("see ![map](x)", "=!["));
        assert!(!found("delete files", "=delete_files"));
    }
}
