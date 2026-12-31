//! Cuts a text into words, numbers and signs.

use crate::lexicon::{self, Role, Sense};
use crate::{Currency, Reason, Span, Watch};

/// What stands before a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Gap {
    None,
    Space,
    /// A tab or three or more spaces: often the next column of a table.
    Wide,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// European or Devanagari digits only.
    Digits,
    /// Letters of any script but Devanagari, starting with a small one or without the difference.
    Small,
    Capital,
    Hindi,
    Sign(char),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Token {
    start: u32,
    end: u32,
    pub shape: Shape,
    pub gap: Gap,
    pub sense: Sense,
    pub role: Role,
}

/// One block of a text. Asking beyond either end is allowed and finds nothing.
#[derive(Clone, Copy)]
pub(crate) struct Tokens<'a> {
    text: &'a str,
    list: &'a [Token],
}

impl<'a> Tokens<'a> {
    pub fn new(text: &'a str, list: &'a [Token]) -> Self {
        Self { text, list }
    }

    /// The same block, but it ends before `end`.
    pub fn until(self, end: usize) -> Self {
        Self {
            text: self.text,
            list: &self.list[..end.min(self.list.len())],
        }
    }

    pub fn len(self) -> usize {
        self.list.len()
    }

    pub fn get(self, at: usize) -> Option<&'a Token> {
        self.list.get(at)
    }

    pub fn before(self, at: usize) -> Option<&'a Token> {
        self.list.get(at.checked_sub(1)?)
    }

    pub fn word(self, at: usize) -> &'a str {
        self.get(at).map_or("", |token| {
            &self.text[token.start as usize..token.end as usize]
        })
    }

    pub fn sense(self, at: usize) -> Sense {
        self.get(at).map_or(Sense::None, |token| token.sense)
    }

    pub fn role(self, at: usize) -> Role {
        self.get(at).map_or(Role::None, |token| token.role)
    }

    /// The gap before a token. The end of the block counts as a new line.
    pub fn gap(self, at: usize) -> Gap {
        self.get(at).map_or(Gap::Line, |token| token.gap)
    }

    pub fn is_digits(self, at: usize) -> bool {
        self.get(at)
            .is_some_and(|token| token.shape == Shape::Digits)
    }

    pub fn sign(self, at: usize) -> Option<char> {
        match self.get(at)?.shape {
            Shape::Sign(sign) => Some(sign),
            _ => None,
        }
    }

    /// A sign with nothing before it and nothing after it.
    pub fn joined_sign(self, at: usize) -> Option<char> {
        let tight = self.gap(at) == Gap::None && self.gap(at + 1) == Gap::None;
        self.sign(at).filter(|_| tight)
    }

    pub fn is_letters(self, at: usize) -> bool {
        self.get(at).is_some_and(|token| {
            matches!(token.shape, Shape::Small | Shape::Capital | Shape::Hindi)
        })
    }

    pub fn is_latin(self, at: usize) -> bool {
        self.get(at)
            .is_some_and(|token| matches!(token.shape, Shape::Small | Shape::Capital))
    }

    pub fn is_capital(self, at: usize) -> bool {
        self.get(at)
            .is_some_and(|token| token.shape == Shape::Capital)
    }

    pub fn is_hindi(self, at: usize) -> bool {
        self.get(at)
            .is_some_and(|token| token.shape == Shape::Hindi)
    }

    /// The value and the length of a number of at most four digits.
    pub fn number(self, at: usize) -> Option<(u16, usize)> {
        if !self.is_digits(at) {
            return None;
        }
        let mut value = 0;
        let mut length = 0;
        for digit in self.word(at).chars() {
            length += 1;
            if length > 4 {
                return None;
            }
            value = value * 10 + digit_value(digit)?;
        }
        Some((value, length))
    }

    /// The place from one token up to, but not with, another.
    pub fn span(self, from: usize, to: usize) -> Span {
        Span {
            start: self.list[from].start as usize,
            end: self.list[to - 1].end as usize,
        }
    }
}

pub(crate) fn digit_value(digit: char) -> Option<u16> {
    let value = match digit {
        '0'..='9' => u32::from(digit) - u32::from('0'),
        '०'..='९' => u32::from(digit) - u32::from('०'),
        _ => return None,
    };
    u16::try_from(value).ok()
}

/// Letters and signs of the Devanagari block that make up words.
fn is_hindi(letter: char) -> bool {
    matches!(letter, '\u{900}'..='\u{963}' | '\u{971}'..='\u{97f}')
}

/// Takes no space on the page. Such characters stand between letters after copying and in PDF text.
fn is_invisible(letter: char) -> bool {
    matches!(
        letter,
        '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
            | '\u{ad}'
    )
}

pub(crate) struct Reader<'a> {
    text: &'a str,
    at: usize,
    room: String,
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            room: String::new(),
        }
    }

    /// Reads up to the next empty line. False at the end of the text.
    pub fn next_block(
        &mut self,
        block: &mut Vec<Token>,
        watch: &mut Watch<'_>,
    ) -> Result<bool, Reason> {
        block.clear();
        loop {
            watch.step()?;
            let (gap, empty_line) = self.skip_gap(watch)?;
            if self.at == self.text.len() || (empty_line && !block.is_empty()) {
                return Ok(!block.is_empty());
            }
            let gap = if block.is_empty() { Gap::Line } else { gap };
            let token = self.token(gap, block.last());
            block.push(token);
        }
    }

    fn skip_gap(&mut self, watch: &mut Watch<'_>) -> Result<(Gap, bool), Reason> {
        let (mut lines, mut spaces, mut tab) = (0_u32, 0_u32, false);
        let mut previous = ' ';
        while let Some(letter) = self.text[self.at..].chars().next() {
            match letter {
                '\n' if previous == '\r' => {}
                '\n' | '\r' | '\u{b}' | '\u{85}' | '\u{2028}' => lines += 1,
                '\u{c}' | '\u{2029}' => lines += 2,
                '\t' => tab = true,
                _ if letter.is_whitespace() => spaces += 1,
                _ if is_invisible(letter) => {}
                _ => break,
            }
            previous = letter;
            self.at += letter.len_utf8();
            if (lines + spaces).is_multiple_of(64) {
                watch.step()?;
            }
        }
        let gap = match (lines, tab, spaces) {
            (1.., _, _) => Gap::Line,
            (0, true, _) | (0, _, 3..) => Gap::Wide,
            (0, false, 1..) => Gap::Space,
            (0, false, 0) => Gap::None,
        };
        Ok((gap, lines > 1))
    }

    fn token(&mut self, gap: Gap, last: Option<&Token>) -> Token {
        let rest = &self.text[self.at..];
        let first = rest.chars().next().unwrap_or(' ');
        let after_hindi = gap == Gap::None && last.is_some_and(|token| token.shape == Shape::Hindi);
        let (shape, length) = if after_hindi && is_short_mark(rest) {
            (Shape::Sign('.'), first.len_utf8())
        } else if digit_value(first).is_some() {
            (
                Shape::Digits,
                run(rest, |letter| digit_value(letter).is_some()),
            )
        } else if is_hindi(first) {
            let joiner = |letter| matches!(letter, '\u{200c}' | '\u{200d}');
            let length = run(rest, |letter| is_hindi(letter) || joiner(letter));
            (Shape::Hindi, rest[..length].trim_end_matches(joiner).len())
        } else if first.is_alphabetic() {
            let shape = if first.is_uppercase() {
                Shape::Capital
            } else {
                Shape::Small
            };
            // Marks such as accents stay with their letter.
            let accent = |letter| matches!(letter, '\u{300}'..='\u{36f}');
            let inside =
                |letter: char| (letter.is_alphabetic() || accent(letter)) && !is_hindi(letter);
            (shape, run(rest, inside))
        } else {
            (Shape::Sign(same_sign(first)), first.len_utf8())
        };
        let (sense, role) = match shape {
            Shape::Small | Shape::Capital | Shape::Hindi => {
                lexicon::look_up(&rest[..length], &mut self.room)
            }
            Shape::Sign(sign) => (sign_sense(sign), Role::None),
            Shape::Digits => (Sense::None, Role::None),
        };
        let start = self.at;
        self.at += length;
        // `find` refuses texts that are too long for these.
        Token {
            start: start as u32,
            end: self.at as u32,
            shape,
            gap,
            sense,
            role,
        }
    }
}

fn run(text: &str, inside: impl Fn(char) -> bool) -> usize {
    text.find(|letter| !inside(letter)).unwrap_or(text.len())
}

/// Hindi short forms end with ॰, a full stop or, very often, the digit ०: "रु०", "लि०".
fn is_short_mark(rest: &str) -> bool {
    let mut letters = rest.chars();
    match letters.next() {
        Some('॰') => true,
        Some('०') => !letters
            .next()
            .is_some_and(|next| ('०'..='९').contains(&next)),
        _ => false,
    }
}

/// Signs that look alike and mean the same here.
fn same_sign(sign: char) -> char {
    match sign {
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{2018}' | '\u{2019}' | '\u{2032}' => '\'',
        '\u{ff06}' => '&',
        '॰' => '.',
        other => other,
    }
}

fn sign_sense(sign: char) -> Sense {
    match sign {
        '₹' | '₨' => Sense::Mark(Currency::Rupee),
        '$' => Sense::Mark(Currency::Dollar),
        '€' => Sense::Mark(Currency::Euro),
        '£' => Sense::Mark(Currency::Pound),
        _ => Sense::None,
    }
}
