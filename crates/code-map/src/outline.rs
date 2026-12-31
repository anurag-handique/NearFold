//! Definitions and comments of one file.

use crate::Language;
use crate::languages::{javascript, python, rust};
use crate::text::{self, Lines};
use crate::tokens::{Reader, Tokens};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

/// How much one file may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    pub time: Duration,
    /// Longer files are refused. Reading one takes up to 20 times its size in memory.
    pub text_bytes: usize,
    /// The rest is left out, and [`Outline::truncated`] says so.
    pub definitions: usize,
    pub comments: usize,
    /// Letters of one comment. Longer ones are cut and end with "…".
    pub comment_letters: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(10),
            text_bytes: 4 << 20,
            definitions: 20_000,
            comments: 20_000,
            comment_letters: 2_000,
        }
    }
}

/// Why a file was not read. The codes are the ones of `nearfold-protocol`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    TooLarge,
    /// It holds a zero, which text never does.
    NotText,
    TimedOut,
    Cancelled,
    /// A mistake in Nearfold.
    Internal,
}

impl Reason {
    /// A fixed code. Never holds file content.
    pub fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::NotText => "not_text",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Reason {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Function,
    /// A function that belongs to a type.
    Method,
    /// Also JavaScript and Python classes.
    Struct,
    Enum,
    Union,
    /// Also TypeScript interfaces.
    Trait,
    /// Another name for a type.
    Type,
    Constant,
    /// Outside of functions. JavaScript's `const` counts as this too.
    Variable,
    /// Also TypeScript namespaces.
    Module,
    Macro,
}

/// The place where something gets its name.
#[derive(Clone, PartialEq, Eq)]
pub struct Definition {
    pub name: String,
    pub kind: Kind,
    /// Counted from 1.
    pub line: u32,
    /// The nearest type, module or function around it.
    pub inside: Option<String>,
}

/// Neighbouring line comments are one comment.
#[derive(Clone, PartialEq, Eq)]
pub struct Comment {
    /// Counted from 1.
    pub first_line: u32,
    pub last_line: u32,
    /// Without the comment signs and without invisible letters. Show it as plain text.
    pub text: String,
    /// Written as documentation: `///`, `/** */` or a Python docstring.
    pub documentation: bool,
}

/// Leaves the names out.
impl fmt::Debug for Definition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Definition")
            .field("kind", &self.kind)
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}

/// Leaves the text out.
impl fmt::Debug for Comment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Comment")
            .field("first_line", &self.first_line)
            .field("last_line", &self.last_line)
            .finish_non_exhaustive()
    }
}

/// Both lists are in the order of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outline {
    pub definitions: Vec<Definition>,
    pub comments: Vec<Comment>,
    /// There were more than [`Limits`] allow.
    pub truncated: bool,
    /// A comment or text was still open at the end of the file, so it is cut off or has a mistake.
    pub unfinished: bool,
}

/// Finds the definitions and comments in the text of one file. The text is read, never run.
pub fn outline(
    text: &str,
    language: Language,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Outline, Reason> {
    // Positions are kept in 32 bits.
    if text.len() > limits.text_bytes.min(1 << 30) {
        return Err(Reason::TooLarge);
    }
    if text.as_bytes().contains(&0) {
        return Err(Reason::NotText);
    }
    // A mistake in a reader must cost one file, not the whole run.
    catch_unwind(AssertUnwindSafe(|| {
        let mut reader = Reader::new(text, limits, cancelled);
        match language {
            Language::Rust => rust::read(&mut reader)?,
            Language::TypeScript => javascript::read(&mut reader, false)?,
            Language::TypeScriptJsx | Language::JavaScript => javascript::read(&mut reader, true)?,
            Language::Python => python::read(&mut reader)?,
        }
        reader.check_now()?;
        let tokens = Tokens::new(text, std::mem::take(&mut reader.tokens));
        let mut out = Collector {
            lines: Lines::new(text),
            limits,
            reader: &reader,
            next_check: 0,
            outline: Outline {
                unfinished: reader.unfinished,
                ..Outline::default()
            },
        };
        match language {
            Language::Rust => rust::define(&tokens, &mut out)?,
            Language::Python => python::define(&tokens, &mut out)?,
            _ => javascript::define(&tokens, &mut out)?,
        }
        reader.check_now()?;
        out.comments(language)?;
        reader.check_now()?;
        out.outline
            .comments
            .sort_by_key(|comment| comment.first_line);
        Ok(out.outline)
    }))
    .unwrap_or(Err(Reason::Internal))
}

pub struct Collector<'a> {
    lines: Lines,
    limits: &'a Limits,
    reader: &'a Reader<'a>,
    next_check: usize,
    outline: Outline,
}

/// No real name is longer.
const MAX_NAME: usize = 500;

impl Collector<'_> {
    /// Call with the number of each token. Looks at the clock now and then.
    pub fn check(&mut self, number: usize) -> Result<(), Reason> {
        if number < self.next_check {
            return Ok(());
        }
        self.next_check = number + 1024;
        self.reader.check_now()
    }

    /// `name` is the number of the token with the name.
    pub fn define(&mut self, tokens: &Tokens<'_>, name: usize, kind: Kind, inside: Option<&str>) {
        if self.outline.definitions.len() >= self.limits.definitions {
            self.outline.truncated = true;
            return;
        }
        let short = |name: &str| text::shown([name].iter(), MAX_NAME);
        let definition = Definition {
            name: short(tokens.get(name)),
            kind,
            line: self.lines.at(tokens.list[name].start as usize),
            inside: inside.map(short),
        };
        self.outline.definitions.push(definition);
    }

    pub fn docstring(&mut self, tokens: &Tokens<'_>, number: usize) {
        let token = tokens.list[number];
        let (start, end) = (token.start as usize, token.end as usize);
        let content = python::inside_quotes(&tokens.text[start..end]);
        self.comment(start, end, content, true);
    }

    fn comment(&mut self, start: usize, end: usize, content: &str, documentation: bool) {
        if self.outline.comments.len() >= self.limits.comments {
            self.outline.truncated = true;
            return;
        }
        let text = text::shown(split_lines(content), self.limits.comment_letters);
        if !text.is_empty() {
            self.outline.comments.push(Comment {
                first_line: self.lines.at(start),
                last_line: self.lines.at(end - 1),
                text,
                documentation,
            });
        }
    }

    fn comments(&mut self, language: Language) -> Result<(), Reason> {
        let reader = self.reader;
        let text = reader.text;
        let sign = if language == Language::Python {
            "#"
        } else {
            "//"
        };
        let mut rest = reader.comments.as_slice();
        while let [first, after @ ..] = rest {
            rest = after;
            if rest.len().is_multiple_of(1024) {
                reader.check_now()?;
            }
            let raw = &text[first.start..first.end];
            if let Some(content) = raw.strip_prefix("/*") {
                let documentation =
                    raw.starts_with("/**") && !raw.starts_with("/***") && raw != "/**/"
                        || language == Language::Rust && raw.starts_with("/*!");
                let content = content.strip_suffix("*/").unwrap_or(content);
                let content = content.trim_start_matches(['*', '!']).trim_end_matches('*');
                let lines = split_lines(content).map(|line| {
                    let line = line.trim_start();
                    line.strip_prefix('*').unwrap_or(line)
                });
                // The same as `comment`, with the star at the start of each line taken off.
                let content = lines.collect::<Vec<_>>().join("\n");
                self.comment(first.start, first.end, &content, documentation);
                continue;
            }
            // Lines that follow each other, in the same style and with nothing before them.
            let documentation = is_line_documentation(raw, language);
            let alone = |start: usize| {
                text[self.lines.start(start)..start]
                    .trim_start_matches('\u{feff}')
                    .trim()
                    .is_empty()
            };
            let mut last = *first;
            let mut content = vec![strip_sign(raw, sign)];
            if alone(first.start) {
                while let [next, after @ ..] = rest {
                    let raw = &text[next.start..next.end];
                    let fits = raw.starts_with(sign)
                        && self.lines.at(next.start) == self.lines.at(last.start) + 1
                        && alone(next.start)
                        && is_line_documentation(raw, language) == documentation;
                    if !fits {
                        break;
                    }
                    content.push(strip_sign(raw, sign));
                    last = *next;
                    rest = after;
                }
            }
            self.comment(first.start, last.end, &content.join("\n"), documentation);
        }
        Ok(())
    }
}

fn is_line_documentation(raw: &str, language: Language) -> bool {
    language == Language::Rust
        && (raw.starts_with("///") && !raw.starts_with("////") || raw.starts_with("//!"))
}

fn strip_sign<'a>(raw: &'a str, sign: &str) -> &'a str {
    let first = sign.chars().next().expect("a sign");
    raw.trim_start_matches(first).trim_start_matches('!')
}

fn split_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n')
        .flat_map(|line| line.trim_end_matches('\r').split('\r'))
}
