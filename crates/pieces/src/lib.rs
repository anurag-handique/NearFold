//! Turns the text of a document into pieces to search and to hand to a model.
//!
//! A reader hands over pages, rows and runs of lines. Those are kept as they are, because they are what the person
//! sees. The pieces here are made from them: cleaned, without the header that stands on every page, about as long as
//! a model should read at once, and cut where a sentence ends. Each knows the passage it begins in, so that its
//! source opens at the right place.

mod letters;
mod repeated;
mod table;

use letters::{Known, join_split_words, plain};
use std::collections::HashSet;

/// Raise this when the same text gives other pieces, so that they are made again.
pub const VERSION: i64 = 1;
/// The most bytes of one piece. The same as what one passage may cost in a question to the model.
pub const PIECE: usize = 900;
/// The most bytes that are repeated from the end of the piece before.
const OVERLAP: usize = 200;

/// What a passage is, as far as it matters for cutting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A page or a slide, which stands alone and can have a header.
    Page,
    /// A row of a table, with tabs between its cells.
    Row,
    /// Lines of a text file, with the number of the first.
    Lines,
    /// Lines of code, which are not sentences.
    Code,
    /// Something that stands alone, such as a stretch of a recording or a footnote.
    Alone,
    /// A paragraph, which goes with its neighbours.
    Paragraph,
}

/// Text as the reader handed it over.
#[derive(Debug, Clone, Copy)]
pub struct Passage<'a> {
    pub id: i64,
    pub kind: Kind,
    /// The number of the page, row or first line.
    pub number: Option<i64>,
    /// The name of the sheet, or the heading above.
    pub label: Option<&'a str>,
    /// The document in an archive. Two of them never share a piece.
    pub inside: Option<&'a str>,
    pub text: &'a str,
}

/// Text that makes sense alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The passages it is from.
    pub first: i64,
    pub last: i64,
    /// The line it begins in, for lines of a text file. Otherwise the number of its first passage.
    pub number: Option<i64>,
    /// The heading above it or the name of its sheet, if the text does not say it.
    pub heading: Option<String>,
    pub text: String,
}

/// A sentence, or a line, or a part of one that is too long.
struct Unit {
    passage: i64,
    number: Option<i64>,
    text: String,
    /// What is between it and the one before.
    gap: &'static str,
    /// A sentence or a paragraph ends here.
    ends: bool,
}

/// The pieces of one document, in reading order.
#[must_use]
pub fn pieces(passages: &[Passage]) -> Vec<Piece> {
    let known = Known::new(passages.iter().map(|passage| passage.text));
    let mut pieces = Vec::new();
    let mut rest = passages;
    while let Some(first) = rest.first() {
        let same = |one: &Passage| {
            one.kind == first.kind
                && one.inside == first.inside
                // Each page can have its own title.
                && (one.kind == Kind::Page || one.label == first.label)
        };
        let (group, after) = rest.split_at(rest.iter().take_while(|one| same(one)).count());
        rest = after;
        match first.kind {
            Kind::Page => pages(group, &known, &mut pieces),
            Kind::Row => rows(group, &mut pieces),
            Kind::Alone => {
                for one in group {
                    pack(
                        &units(one, clean(one, &known), &HashSet::new()),
                        one.label,
                        true,
                        &mut pieces,
                    );
                }
            }
            Kind::Lines | Kind::Paragraph => {
                let mut all = Vec::new();
                for one in group {
                    all.extend(units(one, clean(one, &known), &HashSet::new()));
                }
                pack(&all, first.label, true, &mut pieces);
            }
            Kind::Code => {
                let mut all = Vec::new();
                for one in group {
                    all.extend(code(one));
                }
                pack(&all, first.label, false, &mut pieces);
            }
        }
    }
    pieces
}

fn clean(passage: &Passage, known: &Known) -> Vec<String> {
    let mut lines: Vec<String> = passage.text.split('\n').map(plain).collect();
    join_split_words(&mut lines, known);
    lines
}

fn pages(group: &[Passage], known: &Known, pieces: &mut Vec<Piece>) {
    let lines: Vec<Vec<String>> = group.iter().map(|page| clean(page, known)).collect();
    let numbered: Vec<(Option<i64>, &[String])> = group
        .iter()
        .zip(&lines)
        .map(|(page, lines)| (page.number, lines.as_slice()))
        .collect();
    let left_out = repeated::repeated(&numbered);
    for ((page, lines), out) in group.iter().zip(lines).zip(&left_out) {
        pack(&units(page, lines, out), page.label, true, pieces);
    }
}

fn rows(group: &[Passage], pieces: &mut Vec<Piece>) {
    let cleaned: Vec<String> = group.iter().map(|row| plain(row.text)).collect();
    let texts: Vec<&str> = cleaned.iter().map(String::as_str).collect();
    let header = table::header(&texts);
    let mut all = Vec::new();
    for (at, (row, text)) in group.iter().zip(&texts).enumerate() {
        let named = header
            .as_ref()
            .filter(|(head, _)| at > *head)
            .and_then(|(_, names)| table::named(text, names));
        let text = named.unwrap_or_else(|| {
            let cells = text.split('\t').map(str::trim);
            cells
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
                .join(" | ")
        });
        push(&mut all, row.id, row.number, &text, "\n", true);
    }
    pack(&all, group[0].label, false, pieces);
}

fn code(passage: &Passage) -> Vec<Unit> {
    let mut all = Vec::new();
    for (line, text) in (0..).zip(passage.text.split('\n')) {
        let text = text.trim_end();
        push(
            &mut all,
            passage.id,
            passage.number.map(|first| first + line),
            text,
            "\n",
            true,
        );
    }
    all
}

/// The sentences of a passage, without the lines in `out`.
fn units(passage: &Passage, lines: Vec<String>, out: &HashSet<usize>) -> Vec<Unit> {
    let mut all: Vec<Unit> = Vec::new();
    let mut gap = "\n";
    for (at, line) in lines.iter().enumerate() {
        if out.contains(&at) {
            continue;
        }
        let line = line.trim();
        if line.is_empty() {
            // A paragraph ends, whatever its last mark is.
            if let Some(last) = all.last_mut() {
                last.ends = true;
            }
            gap = "\n\n";
            continue;
        }
        let number = match passage.kind {
            Kind::Lines => passage.number.map(|first| first + at as i64),
            _ => passage.number,
        };
        for sentence in sentences(line) {
            let ends = ends_sentence(sentence);
            push(&mut all, passage.id, number, sentence.trim(), gap, ends);
            gap = " ";
        }
        gap = "\n";
    }
    if let Some(last) = all.last_mut() {
        last.ends = true;
    }
    all
}

/// Adds a unit, in parts if it is longer than a piece.
fn push(
    all: &mut Vec<Unit>,
    passage: i64,
    number: Option<i64>,
    text: &str,
    gap: &'static str,
    ends: bool,
) {
    let (mut rest, mut gap) = (text, gap);
    while !rest.trim().is_empty() {
        let mut to = rest.len();
        if to > PIECE {
            to = rest.floor_char_boundary(PIECE);
            to = rest[..to]
                .rfind(char::is_whitespace)
                .filter(|at| *at > PIECE / 2)
                .unwrap_or(to);
        }
        let (part, after) = rest.split_at(to);
        rest = after.trim_start();
        all.push(Unit {
            passage,
            number,
            text: part.to_owned(),
            gap,
            ends: ends && rest.is_empty(),
        });
        gap = " ";
    }
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', ')', '”', '’', ' '])
        .ends_with(['.', '।', '?', '!', '。', ':'])
}

/// The sentences of a line. All of them together are the line.
fn sentences(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (at, mark) in line.char_indices() {
        let end = at + mark.len_utf8();
        let ends = match mark {
            '।' | '。' => true,
            '.' | '?' | '!' => {
                let word = line[start..at]
                    .rsplit(char::is_whitespace)
                    .next()
                    .unwrap_or("");
                // "Rs. 500", "Dr. Rao", "No. 12" and "A. Sen" go on.
                let short = mark == '.'
                    && word.chars().count() <= 3
                    && word.chars().all(char::is_alphabetic);
                let next = line[end..].trim_start().chars().next();
                line[end..].starts_with(' ') && !short && next.is_some_and(|c| !c.is_lowercase())
            }
            _ => false,
        };
        if ends {
            found.push(&line[start..end]);
            start = end;
        }
    }
    if !line[start..].trim().is_empty() {
        found.push(&line[start..]);
    }
    found
}

/// Puts units together until a piece is full, and goes back to the last end of a sentence if that is not far.
fn pack(units: &[Unit], heading: Option<&str>, overlap: bool, pieces: &mut Vec<Piece>) {
    let mut start = 0;
    // Everything before this is in a piece already.
    let mut done = 0;
    while done < units.len() {
        let mut size = units[start].text.len();
        let mut end = start + 1;
        while end < units.len() && size + units[end].gap.len() + units[end].text.len() <= PIECE {
            size += units[end].gap.len() + units[end].text.len();
            end += 1;
        }
        // Nothing new fits beside what is repeated.
        if end <= done {
            start = done;
            continue;
        }
        if end < units.len() {
            let mut length = size;
            for at in (done.max(start + 1)..end).rev() {
                if units[at].ends {
                    end = at + 1;
                    break;
                }
                length -= units[at].text.len() + units[at].gap.len();
                if length * 2 < PIECE {
                    break;
                }
            }
        }
        let some = &units[start..end];
        let mut text = some[0].text.clone();
        for unit in &some[1..] {
            text.push_str(unit.gap);
            text.push_str(&unit.text);
        }
        if text.contains(char::is_alphanumeric) {
            pieces.push(Piece {
                first: some[0].passage,
                last: some[some.len() - 1].passage,
                number: some[0].number,
                heading: heading
                    .map(|heading| plain(heading).trim().to_owned())
                    .filter(|heading| !heading.is_empty() && !text.contains(heading.as_str())),
                text,
            });
        }
        done = end;
        start = end;
        // The last sentence again, so that "It costs 75 pounds" does not lose what "it" is. A new paragraph starts anew.
        if overlap && end < units.len() && units[end].gap != "\n\n" {
            let from = sentence_start(units, end - 1);
            let length: usize = units[from..end]
                .iter()
                .map(|unit| unit.text.len() + 1)
                .sum();
            if end - from < some.len() && length <= OVERLAP {
                start = from;
            }
        }
    }
}

/// Where the sentence begins that the unit belongs to.
fn sentence_start(units: &[Unit], at: usize) -> usize {
    (0..at)
        .rev()
        .find(|before| units[*before].ends)
        .map_or(0, |before| before + 1)
}
