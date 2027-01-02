//! One way to write what looks the same, and words that were split at the end of a line.

use std::collections::HashSet;

/// One line without what nobody can see, with plain letters for joined and wide ones, and with single spaces. Tabs
/// stay, because they are between the cells of a row.
pub fn plain(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            'ﬀ' => plain.push_str("ff"),
            'ﬁ' => plain.push_str("fi"),
            'ﬂ' => plain.push_str("fl"),
            'ﬃ' => plain.push_str("ffi"),
            'ﬄ' => plain.push_str("ffl"),
            'ﬅ' | 'ﬆ' => plain.push_str("st"),
            '\u{ff01}'..='\u{ff5e}' => {
                plain.extend(char::from_u32(c as u32 - 0xff01 + 0x21));
            }
            // The two joiners stay, because Hindi needs them.
            '\u{ad}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{feff}' => {}
            '\t' => {
                plain.truncate(plain.trim_end_matches(' ').len());
                plain.push('\t');
            }
            c if c.is_whitespace() => {
                if !plain.ends_with([' ', '\t']) {
                    plain.push(' ');
                }
            }
            c => plain.push(c),
        }
    }
    plain.truncate(plain.trim_end().len());
    plain
}

/// The words of a document, in small letters, to tell "insur-ance" from "well-known".
pub struct Known(HashSet<String>);

impl Known {
    pub fn new<'a>(texts: impl Iterator<Item = &'a str>) -> Self {
        let mut words = HashSet::new();
        for text in texts {
            // With its hyphens as well, when they are inside a line.
            for word in text.split(|c: char| !c.is_alphanumeric() && !is_hyphen(c)) {
                let word = word.trim_matches(is_hyphen);
                if word.is_empty() {
                    continue;
                }
                if word.contains(is_hyphen) {
                    words.insert(word.replace(is_hyphen, "-").to_lowercase());
                }
                words.extend(word.split(is_hyphen).map(str::to_lowercase));
            }
        }
        Self(words)
    }

    fn has(&self, word: &str) -> bool {
        self.0.contains(&word.to_lowercase())
    }

    /// What `start` at the end of a line and `end` at the beginning of the next one are together.
    fn join(&self, start: &str, end: &str) -> String {
        let whole = format!("{start}{end}");
        let both = format!("{start}-{end}");
        if !self.has(&whole) && self.has(&both) {
            return both;
        }
        whole
    }
}

fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{2010}' | '\u{2011}')
}

/// Joins a word that goes on in the next line. The second part moves up, so the lines keep their numbers.
pub fn join_split_words(lines: &mut [String], known: &Known) {
    for at in 1..lines.len() {
        let (before, after) = lines.split_at_mut(at);
        let (line, next) = (&mut before[at - 1], &mut after[0]);
        let Some(body) = line.strip_suffix(is_hyphen) else {
            continue;
        };
        let start = body.rfind(|c: char| !c.is_alphabetic()).map_or(0, |at| {
            at + body[at..].chars().next().map_or(1, char::len_utf8)
        });
        let text = next.trim_start();
        let end = text
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(text.len());
        let (first, second) = (&body[start..], &text[..end]);
        // Only in the middle of a word: "A-" and "2024-" are something else, and so is "pre- and".
        if first.chars().count() < 2
            || second.chars().count() < 2
            || !first.ends_with(char::is_lowercase)
            || !second.chars().all(char::is_lowercase)
            || matches!(second, "and" | "or" | "to" | "und" | "oder" | "y" | "et")
        {
            continue;
        }
        let word = known.join(first, second);
        // Marks that follow the word go with it.
        let marks = text[end..]
            .find(|c: char| c.is_whitespace() || c.is_alphanumeric())
            .map_or(text.len(), |at| end + at);
        let joined = format!("{}{word}{}", &body[..start], &text[end..marks]);
        let rest = text[marks..].trim_start().to_owned();
        *line = joined;
        *next = rest;
    }
}
