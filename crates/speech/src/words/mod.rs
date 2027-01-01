//! Turns written text into what a voice can say. The voices know neither numbers as people say them nor, for
//! English, words that are not in their list: those would be left out without a sound.

pub mod english;
pub mod hindi;

/// Longer ones are cut between words, so that the first sound comes soon and no model gets too much at once.
const LONGEST: usize = 160;

/// A part of a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Word(String),
    /// A pause or the end: one of `, ; : . ! ?`
    Mark(char),
}

pub fn is_devanagari(c: char) -> bool {
    ('\u{900}'..='\u{97f}').contains(&c)
}

/// Hindi letters need a voice that knows them.
pub fn is_hindi(text: &str) -> bool {
    text.chars().filter(|c| is_devanagari(*c)).count() * 2
        > text.chars().filter(|c| c.is_alphabetic()).count()
}

fn is_end(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '।' | '॥')
}

/// Cuts text at the ends of its sentences and lines.
pub fn sentences(text: &str) -> Vec<String> {
    let mut done = Vec::new();
    for line in text.split(|c: char| c.is_control() && c != '\t') {
        let (mut start, mut count) = (0, 0);
        let mut letters = line.char_indices().peekable();
        while let Some((at, c)) = letters.next() {
            count += 1;
            let next = letters.peek().map(|(_, next)| *next);
            if (is_end(c) && next.is_none_or(|next| next.is_whitespace() || is_devanagari(next)))
                || (count > LONGEST && matches!(c, ',' | ';' | ':') && next == Some(' '))
                || (count > 2 * LONGEST && c == ' ')
                // Nothing that people read has words of this length.
                || count > 4 * LONGEST
            {
                let end = at + c.len_utf8();
                done.push(line[start..end].trim().to_owned());
                (start, count) = (end, 0);
            }
        }
        done.push(line[start..].trim().to_owned());
    }
    done.retain(|sentence| sentence.chars().any(char::is_alphanumeric));
    done
}

/// The words of one sentence, with its numbers and signs as words of English or Hindi.
pub fn pieces(sentence: &str, in_hindi: bool) -> Vec<Piece> {
    let letters: Vec<char> = sentence.chars().collect();
    let mut out = Out {
        pieces: Vec::new(),
        in_hindi,
    };
    let mut at = 0;
    // Said after the number that it stands before.
    let mut money: Option<[&str; 2]> = None;
    while let Some(&c) = letters.get(at) {
        let before = at.checked_sub(1).map(|at| letters[at]);
        let next = letters.get(at + 1).copied();
        if digit(c).is_some() {
            let (number, end) = Number::read(&letters, at);
            at = end;
            at += out.number(&number, &letters[at..]);
            if let Some(money) = money.take() {
                out.say(money);
            }
            continue;
        }
        if c.is_alphabetic() || is_devanagari(c) && c != '।' && c != '॥' {
            let inside = |at: usize| {
                let c = letters[at];
                let joined = |at: usize| letters.get(at).is_some_and(|c| c.is_alphabetic());
                (c.is_alphabetic() || is_devanagari(c) && !is_end(c) && digit(c).is_none())
                    || matches!(c, '\u{300}'..='\u{36f}' | '\u{200c}' | '\u{200d}')
                    || (matches!(c, '\'' | '’') && joined(at + 1))
            };
            let end = (at..letters.len())
                .find(|&at| !inside(at))
                .unwrap_or(letters.len());
            let word = letters[at..end].iter().collect::<String>();
            out.pieces.push(Piece::Word(word.replace('’', "'")));
            at = end;
            continue;
        }
        at += 1;
        let joins = before.is_some_and(char::is_alphanumeric)
            && next.is_some_and(|next| next.is_alphanumeric());
        match c {
            // Where a source is given, as in "[2]".
            '[' => {
                let end = letters[at..].iter().position(|c| digit(*c).is_none());
                if let Some(end) = end.filter(|end| *end > 0 && letters[at + end] == ']') {
                    at += end + 1;
                }
            }
            '.' if joins => out.say(["dot", "डॉट"]),
            '।' | '॥' => out.mark('.'),
            '.' | '!' | '?' | ',' | ';' => out.mark(c),
            ':' if !joins => out.mark(','),
            '—' | '–' | '(' | ')' => out.mark(','),
            '-' if before == Some(' ') && next == Some(' ') => out.mark(','),
            '-' if before.is_none_or(char::is_whitespace)
                && next.is_some_and(|c| digit(c).is_some()) =>
            {
                out.say(["minus", "माइनस"]);
            }
            '%' => out.say(["percent", "प्रतिशत"]),
            '&' => out.say(["and", "और"]),
            '@' => out.say(["at", "ऐट"]),
            '+' => out.say(["plus", "प्लस"]),
            '=' => out.say(["equals", "बराबर"]),
            '₹' => money = Some(["rupees", "रुपये"]),
            '$' => money = Some(["dollars", "डॉलर"]),
            '€' => money = Some(["euros", "यूरो"]),
            '£' => money = Some(["pounds", "पाउंड"]),
            _ => {}
        }
    }
    while matches!(out.pieces.first(), Some(Piece::Mark(_))) {
        out.pieces.remove(0);
    }
    out.pieces
}

struct Out {
    pieces: Vec<Piece>,
    in_hindi: bool,
}

impl Out {
    fn words(&mut self, text: &str) {
        let words = text.split(' ').filter(|word| !word.is_empty());
        self.pieces
            .extend(words.map(|word| Piece::Word(word.to_owned())));
    }

    /// In English, in Hindi.
    fn say(&mut self, words: [&str; 2]) {
        self.words(words[usize::from(self.in_hindi)]);
    }

    fn mark(&mut self, mark: char) {
        // One pause is enough, and the stronger one wins.
        if let Some(Piece::Mark(last)) = self.pieces.last_mut() {
            if matches!(mark, '.' | '!' | '?') {
                *last = mark;
            }
        } else {
            self.pieces.push(Piece::Mark(mark));
        }
    }

    /// Returns how many letters of the rest belong to the number.
    fn number(&mut self, number: &Number, rest: &[char]) -> usize {
        let word: String = rest.iter().take_while(|c| c.is_alphabetic()).collect();
        let Some(whole) = number.value() else {
            // Like a telephone number: each digit alone.
            for digit in &number.digits {
                let digit = u64::from(*digit);
                let name = if self.in_hindi {
                    hindi::cardinal(digit)
                } else {
                    english::cardinal(digit)
                };
                self.words(&name);
            }
            return 0;
        };
        if self.in_hindi {
            self.words(&if number.is_year() {
                hindi::year(whole)
            } else {
                hindi::cardinal(whole)
            });
        } else if number.decimals.is_empty()
            && matches!(
                word.to_ascii_lowercase().as_str(),
                "st" | "nd" | "rd" | "th"
            )
        {
            self.words(&english::ordinal(whole));
            return word.len();
        } else if number.is_year() {
            self.words(&english::year(whole));
        } else {
            self.words(&english::cardinal(whole));
        }
        if !number.decimals.is_empty() {
            self.say(["point", "दशमलव"]);
            for digit in &number.decimals {
                let digit = u64::from(*digit);
                let name = if self.in_hindi {
                    hindi::cardinal(digit)
                } else {
                    english::cardinal(digit)
                };
                self.words(&name);
            }
        }
        // "12 MB" and "12MB". Alone they would be spelled.
        let gap = usize::from(rest.first() == Some(&' '));
        let unit: String = rest[gap..]
            .iter()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        let names = match unit.as_str() {
            "KB" => ["kilobytes", "किलोबाइट"],
            "MB" => ["megabytes", "मेगाबाइट"],
            "GB" => ["gigabytes", "गीगाबाइट"],
            "TB" => ["terabytes", "टेराबाइट"],
            _ => return 0,
        };
        self.say(names);
        gap + unit.len()
    }
}

/// Of ASCII or of Devanagari.
fn digit(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        '०'..='९' => Some((c as u32 - '०' as u32) as u8),
        _ => None,
    }
}

struct Number {
    digits: Vec<u8>,
    decimals: Vec<u8>,
    /// Written with commas.
    grouped: bool,
}

impl Number {
    /// The number that starts here, and where it ends.
    fn read(letters: &[char], start: usize) -> (Self, usize) {
        let run =
            |from: usize| -> Vec<u8> { letters[from..].iter().map_while(|c| digit(*c)).collect() };
        let mut digits = run(start);
        let mut at = start + digits.len();
        let mut grouped = false;
        // 1,250 and 1,25,000. A list such as "1,2" is not one number.
        while letters.get(at) == Some(&',') && digits.len() <= 15 {
            let group = run(at + 1);
            let ends = !(letters.get(at + 1 + group.len()) == Some(&','));
            if group.len() != 3 && (group.len() != 2 || ends) {
                break;
            }
            at += 1 + group.len();
            digits.extend(group);
            grouped = true;
        }
        let mut decimals = Vec::new();
        if letters.get(at) == Some(&'.') {
            let after = run(at + 1);
            let end = at + 1 + after.len();
            // Not in 192.168.0.1 or 15.08.2024.
            let goes_on = letters.get(end) == Some(&'.')
                && letters.get(end + 1).is_some_and(|c| digit(*c).is_some());
            let follows =
                start > 1 && letters[start - 1] == '.' && digit(letters[start - 2]).is_some();
            if !after.is_empty() && after.len() <= 6 && !goes_on && !follows {
                decimals = after;
                at = end;
            }
        }
        let number = Self {
            digits,
            decimals,
            grouped,
        };
        (number, at)
    }

    /// `None` if its digits are better said one by one.
    fn value(&self) -> Option<u64> {
        let number = &self.digits;
        if number.len() > 12
            || (number.len() > 2 && number[0] == 0)
            || (number.len() > 9 && !self.grouped)
        {
            return None;
        }
        Some(
            number
                .iter()
                .fold(0, |sum, digit| sum * 10 + u64::from(*digit)),
        )
    }

    fn is_year(&self) -> bool {
        self.digits.len() == 4
            && !self.grouped
            && self.decimals.is_empty()
            && self
                .value()
                .is_some_and(|year| (1100..2100).contains(&year))
    }
}

/// For a voice that reads letters: words with the signs that make it pause.
pub fn written(pieces: &[Piece]) -> String {
    let mut text = String::new();
    for piece in pieces {
        match piece {
            Piece::Word(word) => {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(word);
            }
            Piece::Mark(mark) => text.push(*mark),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en(text: &str) -> String {
        written(&pieces(text, false))
    }

    fn hi(text: &str) -> String {
        written(&pieces(text, true))
    }

    #[test]
    fn text_is_cut_into_sentences() {
        assert_eq!(
            sentences("Found invoice.pdf. It has 2.5 pages!\n- Next line\n\n...\nतीन मिलीं। और एक"),
            [
                "Found invoice.pdf.",
                "It has 2.5 pages!",
                "- Next line",
                "तीन मिलीं।",
                "और एक"
            ]
        );
        assert!(sentences(" \n . ").is_empty());
        for long in ["word, ".repeat(900), "word ".repeat(900), "क".repeat(5000)] {
            let cut = sentences(&long);
            assert!(cut.len() > 5 && cut.iter().all(|one| one.chars().count() <= 4 * LONGEST + 1));
            let count = |text: &str| text.chars().filter(|c| c.is_alphabetic()).count();
            assert_eq!(
                cut.iter().map(|one| count(one)).sum::<usize>(),
                count(&long)
            );
        }
    }

    #[test]
    fn numbers_and_signs_become_english() {
        for (text, said) in [
            ("I found 3 files.", "I found three files."),
            ("It is 12.5 MB.", "It is twelve point five megabytes."),
            ("12MB, 0 KB", "twelve megabytes, zero kilobytes"),
            (
                "₹1,25,000 or $1,250",
                "one hundred twenty five thousand rupees or one thousand two hundred fifty dollars",
            ),
            (
                "since 2025 and 1999",
                "since twenty twenty five and nineteen ninety nine",
            ),
            (
                "in 2005, 1,999 on the 21st",
                "in two thousand five, one thousand nine hundred ninety nine on the twenty first",
            ),
            ("invoice_2025.pdf", "invoice twenty twenty five dot pdf"),
            (
                "15/08/2024 at 10:30",
                "fifteen eight twenty twenty four at ten thirty",
            ),
            (
                "call 0044 9876543210",
                "call zero zero four four nine eight seven six five four three two one zero",
            ),
            (
                "The rent [2] is 50% (half).",
                "The rent is fifty percent, half.",
            ),
            ("It’s -5 & falling", "It's minus five and falling"),
            ("1,2 and 3", "one, two and three"),
            (
                "192.168.0.1",
                "one hundred ninety two dot one hundred sixty eight dot zero dot one",
            ),
            ("**Bold** – \"quoted\"", "Bold, quoted"),
        ] {
            assert_eq!(en(text), said, "{text}");
        }
    }

    #[test]
    fn numbers_and_signs_become_hindi() {
        for (text, said) in [
            ("मुझे 3 फ़ाइलें मिलीं।", "मुझे तीन फ़ाइलें मिलीं."),
            (
                "2025 की रिपोर्ट में ४८ पन्ने",
                "दो हज़ार पच्चीस की रिपोर्ट में अड़तालीस पन्ने",
            ),
            (
                "इसका आकार 12.5 MB है।",
                "इसका आकार बारह दशमलव पाँच मेगाबाइट है.",
            ),
            ("कुल ₹1,250 है", "कुल एक हज़ार दो सौ पचास रुपये है"),
            ("invoice_1999.pdf", "invoice उन्नीस सौ निन्यानवे डॉट pdf"),
        ] {
            assert_eq!(hi(text), said, "{text}");
        }
        assert!(is_hindi("किराया 18,500 है") && !is_hindi("The rent (किराया) is 18,500."));
        assert!(!is_hindi(""));
    }

    #[test]
    fn nothing_makes_it_stumble() {
        for text in [
            "",
            ".",
            "[",
            "[1",
            "₹",
            "0",
            "9".repeat(5000).as_str(),
            "1,",
            "1.",
            "-",
            "\u{301}",
            "'",
            "a'",
            "1,234,",
            "१,२३",
        ] {
            let _ = (en(text), hi(text));
        }
    }
}
