//! What the readers of all languages produce, and the limits they work under.

use crate::{Limits, Reason};
use std::time::Instant;

pub type Result<T> = std::result::Result<T, Reason>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    /// Text in quotes, and in JavaScript also patterns and markup.
    Text,
    Number,
    /// One or more signs that belong together.
    Sign,
    /// The end of a statement. Only for Python.
    Line,
}

/// Positions are bytes. [`Limits::text_bytes`] keeps them far below the largest `u32`.
#[derive(Debug, Clone, Copy)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub end: u32,
}

/// Markers included.
#[derive(Debug, Clone, Copy)]
pub struct RawComment {
    pub start: usize,
    pub end: usize,
}

/// Goes through the text once, from start to end.
pub struct Reader<'a> {
    pub text: &'a str,
    pub at: usize,
    pub tokens: Vec<Token>,
    pub comments: Vec<RawComment>,
    /// Something was still open at the end.
    pub unfinished: bool,
    /// For JavaScript: see `pattern` there.
    pub no_pattern_before: usize,
    limits: &'a Limits,
    started: Instant,
    cancelled: &'a dyn Fn() -> bool,
    next_check: usize,
}

const CHECK_EVERY: usize = 64 << 10;

impl<'a> Reader<'a> {
    pub fn new(text: &'a str, limits: &'a Limits, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            text,
            at: 0,
            tokens: Vec::new(),
            comments: Vec::new(),
            unfinished: false,
            no_pattern_before: 0,
            limits,
            started: Instant::now(),
            cancelled,
            next_check: 0,
        }
    }

    /// Call once for every token.
    pub fn check(&mut self) -> Result<()> {
        if self.at < self.next_check {
            return Ok(());
        }
        self.next_check = self.at + CHECK_EVERY;
        self.check_now()
    }

    pub fn check_now(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(Reason::Cancelled)
        } else if self.started.elapsed() >= self.limits.time {
            Err(Reason::TimedOut)
        } else {
            Ok(())
        }
    }

    /// The byte `ahead` of the current one, or 0 after the end.
    pub fn byte(&self, ahead: usize) -> u8 {
        self.text
            .as_bytes()
            .get(self.at + ahead)
            .copied()
            .unwrap_or(0)
    }

    pub fn is_at_end(&self) -> bool {
        self.at >= self.text.len()
    }

    pub fn follows(&self, wanted: &str) -> bool {
        self.text.as_bytes()[self.at..].starts_with(wanted.as_bytes())
    }

    pub fn letter(&self) -> Option<char> {
        self.text.get(self.at..)?.chars().next()
    }

    pub fn push(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            start: start as u32,
            end: self.at as u32,
        });
    }

    /// The last token before here, or an empty text.
    pub fn last(&self) -> &'a str {
        self.tokens.last().map_or("", |token| {
            &self.text[token.start as usize..token.end as usize]
        })
    }

    /// Moves to `end`, or to the end of the text if it is not there.
    pub fn skip_past(&mut self, end: &str) {
        match find(&self.text.as_bytes()[self.at..], end.as_bytes()) {
            Some(offset) => self.at += offset + end.len(),
            None => {
                self.at = self.text.len();
                self.unfinished = true;
            }
        }
    }

    /// A backslash and the letter after it.
    pub fn skip_escaped(&mut self) {
        self.at += 1;
        // `\r\n` counts as one.
        self.at += usize::from(self.follows("\r\n"));
        self.at += self.letter().map_or(0, char::len_utf8);
    }

    pub fn skip_line(&mut self) {
        while !self.is_at_end() && !matches!(self.byte(0), b'\n' | b'\r') {
            self.at += 1;
        }
    }

    pub fn line_comment(&mut self) {
        let start = self.at;
        self.skip_line();
        self.comments.push(RawComment {
            start,
            end: self.at,
        });
    }

    /// Reads a word if one starts here. `extra` are signs that count as letters.
    pub fn word(&mut self, extra: &[u8]) -> bool {
        let start = self.at;
        while let Some(letter) = self.letter() {
            let part = letter == '_'
                || letter.is_alphanumeric()
                || letter.is_ascii() && extra.contains(&(letter as u8))
                // Marks that belong to the letter before, as in Hindi.
                || self.at > start && is_mark(letter);
            if !part || self.at == start && letter.is_numeric() {
                break;
            }
            self.at += letter.len_utf8();
        }
        if self.at == start {
            return false;
        }
        self.push(TokenKind::Word, start);
        true
    }

    /// Letters are included, so that `0xff` and `1e5` are one number.
    pub fn number(&mut self) {
        let start = self.at;
        while self.byte(0).is_ascii_alphanumeric() || self.byte(0) == b'_' {
            self.at += 1;
        }
        self.push(TokenKind::Number, start);
    }

    /// Anything else. Letters that no language uses are skipped.
    pub fn sign(&mut self, pairs: &[&str]) {
        let start = self.at;
        if let Some(pair) = pairs.iter().find(|pair| self.follows(pair)) {
            self.at += pair.len();
        } else {
            let letter = self.letter().expect("not at the end");
            self.at += letter.len_utf8();
            if !letter.is_ascii() {
                return;
            }
        }
        self.push(TokenKind::Sign, start);
    }
}

fn is_mark(letter: char) -> bool {
    // The joiners, and the combining marks of the scripts from Devanagari to Malayalam and of Latin.
    matches!(letter, '\u{200c}' | '\u{200d}' | '\u{300}'..='\u{36f}' | '\u{93c}' | '\u{94d}' | '\u{951}'..='\u{954}')
        || matches!(letter as u32, 0x980..=0xd7f if matches!(letter as u32 & 0x7f, 0x3c | 0x4d))
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    let first = wanted[0];
    let mut at = 0;
    loop {
        at += bytes.get(at..)?.iter().position(|&byte| byte == first)?;
        if bytes[at..].starts_with(wanted) {
            return Some(at);
        }
        at += 1;
    }
}

/// All tokens of a file, with the partner of every bracket.
pub struct Tokens<'a> {
    pub text: &'a str,
    pub list: Vec<Token>,
    partners: Vec<u32>,
}

const NONE: u32 = u32::MAX;

impl<'a> Tokens<'a> {
    pub fn new(text: &'a str, list: Vec<Token>) -> Self {
        let mut partners = vec![NONE; list.len()];
        let mut open: Vec<(u8, usize)> = Vec::new();
        for (number, token) in list.iter().enumerate() {
            if token.kind != TokenKind::Sign || token.end - token.start != 1 {
                continue;
            }
            let sign = text.as_bytes()[token.start as usize];
            let opening = match sign {
                b'(' | b'[' | b'{' => {
                    open.push((sign, number));
                    continue;
                }
                b')' => b'(',
                b']' => b'[',
                b'}' => b'{',
                _ => continue,
            };
            // A bracket that does not fit is ignored, so that one mistake does not spoil the rest.
            // Only the last few are compared, which keeps the time in proportion to the text.
            let depth = open
                .iter()
                .rev()
                .take(8)
                .position(|&(sign, _)| sign == opening);
            if let Some(depth) = depth {
                let place = open.len() - 1 - depth;
                partners[open[place].1] = number as u32;
                partners[number] = open[place].1 as u32;
                open.truncate(place);
            }
        }
        Self {
            text,
            list,
            partners,
        }
    }

    /// The text of a token, or an empty text outside the list. Text in quotes is given as `"`, so that
    /// it is never taken for a sign or a word.
    pub fn get(&self, number: usize) -> &'a str {
        match self.list.get(number) {
            None => "",
            Some(token) if token.kind == TokenKind::Text => "\"",
            Some(token) => &self.text[token.start as usize..token.end as usize],
        }
    }

    pub fn before(&self, number: usize) -> &'a str {
        number.checked_sub(1).map_or("", |number| self.get(number))
    }

    pub fn is_word(&self, number: usize) -> bool {
        self.list
            .get(number)
            .is_some_and(|token| token.kind == TokenKind::Word)
    }

    pub fn partner(&self, number: usize) -> Option<usize> {
        self.partners
            .get(number)
            .filter(|&&partner| partner != NONE)
            .map(|&partner| partner as usize)
    }

    /// The token after `number`, or after its partner if it opens a bracket.
    pub fn next(&self, number: usize) -> usize {
        self.partner(number)
            .filter(|&partner| partner > number)
            .unwrap_or(number)
            + 1
    }

    /// The token after `<...>`, if there is one at `number`. At most 200 tokens long.
    pub fn after_angles(&self, number: usize) -> Option<usize> {
        if self.get(number) != "<" {
            return Some(number);
        }
        let mut depth = 0_usize;
        let mut at = number;
        for _ in 0..200 {
            match self.get(at) {
                "<" => depth += 1,
                ">" => depth -= 1,
                "" | ";" => return None,
                _ => {}
            }
            at = self.next(at);
            if depth == 0 {
                return Some(at);
            }
        }
        None
    }
}
