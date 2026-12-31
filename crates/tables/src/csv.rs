//! A CSV file is one table.

use crate::guard::{Result, Stop};
use crate::table::{Limits, MAX_COLUMNS, Out, Place, Table};
use nearfold_extract_office::{Kind, Place as TextPlace, extract};
use std::io::{Read, Seek};

pub fn read(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    out: &mut Out<'_>,
) -> Result<()> {
    let (text, cut) = text(input, limits, cancelled, out)?;
    let mut rest = text.as_str();
    let mut separator = separator(rest);
    // Excel's own way to name the separator. It does not count as a row there either.
    if let Some(line) = rest.lines().next()
        && let Some(named) = line.strip_prefix("sep=")
        && let &[byte] = named.as_bytes()
        && byte.is_ascii_punctuation() | (byte == b'\t')
    {
        separator = byte;
        rest = &rest[(line.len() + 1).min(rest.len())..];
    }
    let mut rows = Vec::new();
    let mut quotes = true;
    let mut cells = 0;
    let mut truncated = cut;
    while !rest.is_empty() {
        if rows.len() % 1024 == 0 && cancelled() {
            return Err(crate::types::Reason::Cancelled.into());
        }
        let (row, length) = match record(rest, separator, quotes) {
            Some(found) => found,
            None => {
                // A quote that never closes would swallow the rest of the file: read it as a plain mark.
                quotes = false;
                record(rest, separator, quotes).unwrap_or_default()
            }
        };
        // One more than fits, so that `Out` sees that something is missing.
        cells += row.len();
        rows.push(row);
        rest = &rest[length.max(1).min(rest.len())..];
        if cells > out.cells_left() {
            truncated |= !rest.is_empty();
            break;
        }
    }
    let blank = |row: &Vec<String>| row.iter().all(|cell| cell.is_empty());
    while rows.last().is_some_and(blank) {
        rows.pop();
    }
    let first = rows.iter().take_while(|row| blank(row)).count();
    rows.drain(..first);
    out.table(Table {
        place: Place::Rows {
            first: first as u64 + 1,
            last: (first + rows.len()) as u64,
        },
        columns: 0,
        rows,
        merged: false,
        nested: false,
        uncalculated: 0,
        truncated,
        doubt: None,
    })
}

/// The decoded text, and whether its end is missing. The text reader hands over pieces without the blank
/// lines around them; their line numbers say where those were.
fn text(
    input: impl Read + Seek,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    out: &mut Out<'_>,
) -> Result<(String, bool)> {
    let mut text = String::new();
    let mut line = 1;
    let mut before = (0, 0);
    let summary = extract(input, Kind::Text, &limits.file, cancelled, &mut |part| {
        let TextPlace::Lines { first, last } = *part.place else {
            return;
        };
        // A very long line comes in several pieces with the same place.
        if (first, last) != before {
            for _ in line..first {
                text.push('\n');
            }
        }
        text.push_str(part.text);
        (line, before) = (last, (first, last));
    })
    .map_err(Stop::Because)?;
    out.summary.encoding_guessed = summary.encoding_guessed;
    out.summary.replaced = summary.replaced;
    Ok((text, summary.truncated))
}

/// Reads one row and returns it with its length, line break included. `None` when a quoted cell never
/// ends.
fn record(text: &str, separator: u8, quotes: bool) -> Option<(Vec<String>, usize)> {
    let bytes = text.as_bytes();
    let mut row = Vec::new();
    let mut at = 0;
    loop {
        let mut cell = String::new();
        if quotes && bytes.get(at) == Some(&b'"') {
            at += 1;
            loop {
                let close = at + text[at..].find('"')?;
                cell.push_str(&text[at..close]);
                at = close + 1;
                if bytes.get(at) != Some(&b'"') {
                    break;
                }
                cell.push('"');
                at += 1;
            }
        }
        // The rest of the cell. After a closing quote this is normally empty.
        let end = bytes[at..]
            .iter()
            .position(|&byte| byte == separator || byte == b'\n')
            .map_or(bytes.len(), |length| at + length);
        cell.push_str(&text[at..end]);
        if row.len() < MAX_COLUMNS {
            row.push(cell.trim().to_owned());
        }
        match bytes.get(end) {
            Some(b'\n') => return Some((row, end + 1)),
            Some(_) => at = end + 1,
            None => return Some((row, end)),
        }
    }
}

/// The separator that gives the first rows the same number of cells. A comma comes last, because files
/// separated by semicolons often have decimal commas. Like the text reader, but line breaks inside a
/// quoted cell do not end a row here.
fn separator(text: &str) -> u8 {
    b"\t;|,"
        .iter()
        .copied()
        .find(|&separator| {
            let mut counts = Vec::new();
            let (mut count, mut blank, mut quoted) = (0, true, false);
            for byte in text.bytes().chain(*b"\n") {
                quoted ^= byte == b'"';
                if byte == b'\n' && !quoted {
                    if !blank {
                        counts.push(count);
                    }
                    (count, blank) = (0, true);
                    if counts.len() == 10 {
                        break;
                    }
                } else {
                    blank &= byte.is_ascii_whitespace();
                    count += usize::from(byte == separator && !quoted);
                }
            }
            counts
                .first()
                .is_some_and(|&first| first > 0 && counts.iter().all(|&count| count == first))
        })
        .unwrap_or(b',')
}
