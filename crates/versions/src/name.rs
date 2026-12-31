//! What a file name says about the version.

/// A sign of a version in a file name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Mark {
    /// "v2" is `[2]` and "version 2.1" is `[2, 1]`.
    Number(Vec<u32>),
    /// "Copy of", "- Copy" or "(1)", with the number if there is one.
    Copy(Option<u32>),
    Stage(Stage),
}

/// A word that people use for the state of a document. It is what the name says, not what is true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Draft,
    Revised,
    Final,
    Signed,
    Old,
    New,
}

/// A name, taken apart.
#[derive(Clone, Default)]
pub(crate) struct Name {
    /// The words that are not marks, in lower case and sorted.
    pub words: Vec<String>,
    /// The same words in their order and without spaces, so that "ProjectPlan" is "project plan".
    pub title: String,
    /// Numbers that are not marks, such as in "invoice-0412". They tell documents apart.
    pub numbers: Vec<String>,
    pub marks: Vec<Mark>,
    /// The name ends with a small number that may be a version, as in "proposal 2".
    pub trailing: Option<u32>,
}

struct Token {
    text: String,
    digits: bool,
    /// Only a dot stands between this and the token before.
    after_dot: bool,
    bracketed: bool,
}

pub(crate) fn read(name: &str) -> Name {
    let tokens = tokens(stem(name));
    let mut result = Name::default();
    let mut at = 0;
    while at < tokens.len() {
        let token = &tokens[at];
        let first = at == 0;
        at += 1;
        result.trailing = None;
        if token.digits {
            match small(&token.text, 3) {
                Some(number) if token.bracketed && !first => {
                    result.marks.push(Mark::Copy(Some(number)));
                }
                _ => {
                    if !token.text.starts_with('0') && !first {
                        result.trailing = small(&token.text, 2);
                    }
                    let digits = token.text.trim_start_matches('0');
                    result.numbers.push(digits.to_owned());
                }
            }
            continue;
        }
        match token.text.as_str() {
            "v" | "ver" | "vers" | "version" | "rev" | "revision" | "संस्करण" => {
                let mut parts = Vec::new();
                while let Some(part) = tokens.get(at).filter(|next| {
                    next.digits && !next.bracketed && (parts.is_empty() || next.after_dot)
                }) {
                    let Ok(number) = part.text.parse() else { break };
                    parts.push(number);
                    at += 1;
                }
                if !parts.is_empty() {
                    result.marks.push(Mark::Number(parts));
                } else if token.text == "v" {
                    // As in "India v Australia".
                    result.word(&token.text);
                }
            }
            "copy" | "प्रतिलिपि" => {
                if tokens.get(at).is_some_and(|next| next.text == "of") {
                    at += 1;
                }
                let number = number_after(&tokens, &mut at);
                result.marks.push(Mark::Copy(number));
            }
            word => match stage(word) {
                Some(stage) => {
                    result.marks.push(Mark::Stage(stage));
                    // "final 2" is a second final one.
                    if let Some(number) = number_after(&tokens, &mut at) {
                        result.marks.push(Mark::Number(vec![number]));
                    }
                }
                None => result.word(word),
            },
        }
    }
    result.words.sort_unstable();
    result.words.dedup();
    result
}

impl Name {
    fn word(&mut self, word: &str) {
        self.title.push_str(word);
        self.words.push(word.to_owned());
    }

    /// Takes the small number at the end for a version.
    pub fn trailing_is_version(&mut self) {
        if let Some(number) = self.trailing.take() {
            self.numbers.pop();
            self.marks.push(Mark::Number(vec![number]));
        }
    }

    /// The version number, if the name has exactly one.
    pub fn number(&self) -> Option<&[u32]> {
        let mut numbers = self.marks.iter().filter_map(|mark| match mark {
            Mark::Number(parts) => Some(parts.as_slice()),
            _ => None,
        });
        numbers.next().filter(|_| numbers.next().is_none())
    }
}

fn stage(word: &str) -> Option<Stage> {
    Some(match word {
        "draft" | "मसौदा" | "प्रारूप" => Stage::Draft,
        "revised" | "updated" | "edited" | "corrected" | "संशोधित" => Stage::Revised,
        "final" | "अंतिम" => Stage::Final,
        "signed" | "हस्ताक्षरित" => Stage::Signed,
        "old" | "backup" | "पुराना" | "पुरानी" => Stage::Old,
        "new" | "latest" | "नया" | "नई" => Stage::New,
        _ => return None,
    })
}

/// A small number directly after a mark. A date after it is left alone.
fn number_after(tokens: &[Token], at: &mut usize) -> Option<u32> {
    let next = tokens.get(*at).filter(|next| next.digits)?;
    if !next.bracketed && tokens.get(*at + 1).is_some_and(|after| after.digits) {
        return None;
    }
    let number = small(&next.text, 2)?;
    *at += 1;
    Some(number)
}

fn small(digits: &str, most: usize) -> Option<u32> {
    (digits.len() <= most)
        .then(|| digits.parse().ok())
        .flatten()
}

/// Without the extension. The end of "plan v2.1" is not one.
fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, end))
            if !stem.is_empty()
                && (1..=8).contains(&end.len())
                && end.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && end.bytes().any(|byte| byte.is_ascii_alphabetic()) =>
        {
            stem
        }
        _ => name,
    }
}

fn digit(letter: char) -> Option<char> {
    match letter {
        '0'..='9' => Some(letter),
        '\u{966}'..='\u{96f}' => char::from_digit(u32::from(letter) - 0x966, 10),
        _ => None,
    }
}

/// Signs that belong to a word but do not count as letters by themselves, mostly in Hindi, are included.
fn in_word(letter: char) -> bool {
    letter.is_alphanumeric()
        || matches!(letter, '\u{300}'..='\u{36f}' | '\u{900}'..='\u{963}' | '\u{200c}' | '\u{200d}')
}

fn tokens(stem: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut letters = stem.chars().peekable();
    // What stands between the last token and here.
    let mut between = String::new();
    while let Some(letter) = letters.next() {
        if !in_word(letter) {
            between.push(letter);
            continue;
        }
        let digits = digit(letter).is_some();
        let mut text = String::new();
        let mut last = letter;
        push(&mut text, letter);
        while let Some(&next) = letters.peek() {
            // "ProjectPlan" is two words.
            let new_word = last.is_lowercase() && next.is_uppercase();
            if !in_word(next) || digit(next).is_some() != digits || new_word {
                break;
            }
            push(&mut text, next);
            last = next;
            letters.next();
        }
        tokens.push(Token {
            digits,
            after_dot: between == ".",
            bracketed: between.ends_with('(') && letters.peek() == Some(&')'),
            text,
        });
        between.clear();
    }
    tokens
}

fn push(text: &mut String, letter: char) {
    match digit(letter) {
        Some(digit) => text.push(digit),
        None => text.extend(letter.to_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_told_from_the_title() {
        use Mark::{Copy, Number, Stage as Is};
        let cases: &[(&str, &str, &[&str], &[Mark])] = &[
            (
                "project-proposal-v1.docx",
                "projectproposal",
                &[],
                &[Number(vec![1])],
            ),
            (
                "ProjectProposal V3.docx",
                "projectproposal",
                &[],
                &[Number(vec![3])],
            ),
            ("plan version 2.1", "plan", &[], &[Number(vec![2, 1])]),
            ("report (1).pdf", "report", &[], &[Copy(Some(1))]),
            ("report - Copy (2).pdf", "report", &[], &[Copy(Some(2))]),
            ("Copy of report.pdf", "report", &[], &[Copy(None)]),
            (
                "proposal_final2.docx",
                "proposal",
                &[],
                &[Is(Stage::Final), Number(vec![2])],
            ),
            ("final 2025.docx", "", &["2025"], &[Is(Stage::Final)]),
            (
                "final 2-10-2025.docx",
                "",
                &["2", "10", "2025"],
                &[Is(Stage::Final)],
            ),
            ("invoice-0412.pdf", "invoice", &["412"], &[]),
            ("budget (2025).xlsx", "budget", &["2025"], &[]),
            ("India v Australia.txt", "indiavaustralia", &[], &[]),
            ("अनुबंध संस्करण २.docx", "अनुबंध", &[], &[Number(vec![2])]),
            ("प्रस्ताव अंतिम.docx", "प्रस्ताव", &[], &[Is(Stage::Final)]),
            ("v99999999999.txt", "v", &["99999999999"], &[]),
            ("", "", &[], &[]),
        ];
        for (name, title, numbers, marks) in cases {
            let read = read(name);
            assert_eq!(read.title, *title, "{name}");
            assert_eq!(read.numbers, *numbers, "{name}");
            assert_eq!(read.marks, *marks, "{name}");
        }
    }
}
