//! Text, Markdown, CSV and code.

use crate::guard::{Result, Source};
use crate::out::{Out, PIECE, PIECE_MAX, short};
use crate::types::{Limits, Place, Reason};
use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use std::io::{Read, Seek};

fn load(input: impl Read + Seek, limits: &Limits, out: &mut Out<'_>) -> Result<String> {
    let guard = out.guard;
    let source = Source::new(input, guard)?;
    if source.size() > limits.text_file_bytes {
        return Err(Reason::TooLarge.into());
    }
    let mut bytes = Vec::new();
    // `take`, because a file that is being written to can grow after its size was read.
    source
        .take(limits.text_file_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| guard.explain(Reason::Unreadable))?;
    if bytes.len() as u64 > limits.text_file_bytes {
        return Err(Reason::TooLarge.into());
    }
    if is_other_format(&bytes) {
        return Err(Reason::WrongType.into());
    }
    decode(bytes, out)
}

/// A known format under the name of a text file. A small one can have no zero bytes, and would then be
/// read as text in some old encoding. Every mark but that of PDF has bytes that text does not start with.
fn is_other_format(bytes: &[u8]) -> bool {
    const MARKS: &[&[u8]] = &[
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
        b"\x89PNG\r\n\x1a\n",
        b"\xff\xd8\xff",
        b"\x1f\x8b\x08",
        b"7z\xbc\xaf\x27\x1c",
        b"Rar!\x1a\x07",
        b"\xfd7zXZ\0",
        b"\x28\xb5\x2f\xfd",
    ];
    let start = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let pdf = start.trim_ascii_start().strip_prefix(b"%PDF-");
    pdf.is_some_and(|version| version.first().is_some_and(u8::is_ascii_digit))
        || MARKS.iter().any(|mark| bytes.starts_with(mark))
}

fn decode(bytes: Vec<u8>, out: &mut Out<'_>) -> Result<String> {
    // UTF-32 starts like UTF-16, and nothing common writes it.
    if bytes.starts_with(&[0xff, 0xfe, 0, 0]) {
        return Err(Reason::Unsupported.into());
    }
    let marked = Encoding::for_bom(&bytes);
    let (encoding, mark) = marked.unwrap_or((UTF_8, 0));
    if marked.is_none() {
        if let Some(encoding) = unmarked_utf16(&bytes) {
            return finish(&bytes, encoding, out);
        }
        match std::str::from_utf8(&bytes) {
            Ok(_) => {}
            Err(_) if bytes.contains(&0) => return Err(Reason::NotText.into()),
            Err(_) if mostly_utf8(&bytes) => {}
            Err(_) => {
                let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
                detector.feed(&bytes, true);
                out.summary.encoding_guessed = true;
                return finish(&bytes, detector.guess(None, Utf8Detection::Deny), out);
            }
        }
    }
    finish(&bytes[mark..], encoding, out)
}

fn finish(bytes: &[u8], encoding: &'static Encoding, out: &mut Out<'_>) -> Result<String> {
    let (text, replaced) = encoding.decode_without_bom_handling(bytes);
    // Text has almost no control characters; programs and pictures are full of them.
    let odd = text
        .bytes()
        .filter(|byte| matches!(byte, 1..=8 | 0x0e..=0x1a | 0x1c..=0x1f | 0x7f))
        .count();
    if text.contains('\0') || odd > text.len() / 50 + 4 {
        return Err(Reason::NotText.into());
    }
    out.summary.encoding = Some(encoding.name());
    out.summary.replaced = replaced;
    // One kind of line break, so that lines can be counted.
    Ok(if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.into_owned()
    })
}

/// Windows programs write UTF-16 without a mark now and then. Only text that is mainly Latin can be
/// recognised: every second byte is then zero.
fn unmarked_utf16(bytes: &[u8]) -> Option<&'static Encoding> {
    let sample = &bytes[..bytes.len().min(4096) & !1];
    if sample.len() < 4 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let zeros = |offset| {
        sample
            .iter()
            .skip(offset)
            .step_by(2)
            .filter(|&&b| b == 0)
            .count()
    };
    let (even, odd, pairs) = (zeros(0), zeros(1), sample.len() / 2);
    if even == 0 && odd * 10 > pairs * 7 {
        Some(UTF_16LE)
    } else if odd == 0 && even * 10 > pairs * 7 {
        Some(UTF_16BE)
    } else {
        None
    }
}

/// A UTF-8 file with a few damaged bytes, rather than a file in an older encoding.
fn mostly_utf8(bytes: &[u8]) -> bool {
    let (mut good, mut bad) = (0_usize, 0_usize);
    for chunk in bytes.utf8_chunks() {
        good += chunk
            .valid()
            .chars()
            .filter(|character| !character.is_ascii())
            .count();
        bad += usize::from(!chunk.invalid().is_empty());
    }
    good > bad * 4
}

/// Gathers whole lines into pieces and remembers which lines they are.
struct Lines<'o, 'a, F> {
    out: &'o mut Out<'a>,
    place: F,
    pending: String,
    first: u64,
    last: u64,
}

impl<F: Fn(u64, u64) -> Place> Lines<'_, '_, F> {
    fn line(&mut self, number: u64, line: &str) -> Result<()> {
        if self.pending.len() + line.len() > PIECE_MAX {
            self.flush()?;
        }
        if self.pending.is_empty() {
            self.first = number;
        } else {
            self.pending.push('\n');
        }
        // An empty first line would be lost, and the count with it.
        if self.pending.is_empty() && line.trim().is_empty() {
            return Ok(());
        }
        self.pending.push_str(line);
        self.last = number;
        if self.pending.len() >= PIECE {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        if !self.pending.is_empty() {
            // Blank lines at the end are not part of the piece.
            let text = self.pending.trim_end();
            let blank = self.pending[text.len()..].matches('\n').count() as u64;
            let place = (self.place)(self.first, self.last - blank);
            self.out.part(&place, text)?;
            self.pending.clear();
        }
        Ok(())
    }
}

pub fn lines(input: impl Read + Seek, limits: &Limits, out: &mut Out<'_>) -> Result<()> {
    let text = load(input, limits, out)?;
    let mut lines = Lines {
        out,
        place: |first, last| Place::Lines { first, last },
        pending: String::new(),
        first: 1,
        last: 1,
    };
    for (number, line) in (1..).zip(text.split('\n')) {
        lines.line(number, line)?;
    }
    lines.flush()
}

pub fn markdown(input: impl Read + Seek, limits: &Limits, out: &mut Out<'_>) -> Result<()> {
    let text = load(input, limits, out)?;
    let all: Vec<&str> = text.split('\n').collect();
    let headings = headings(&all);
    let starts = std::iter::once((0, None)).chain(
        headings
            .iter()
            .map(|(line, title)| (*line, Some(short(title)))),
    );
    let ends = headings.iter().map(|(line, _)| *line).chain([all.len()]);
    for ((start, heading), end) in starts.zip(ends) {
        let mut lines = Lines {
            out: &mut *out,
            place: |first, last| Place::Heading {
                heading: heading.clone(),
                first,
                last,
            },
            pending: String::new(),
            first: 1,
            last: 1,
        };
        for (number, line) in (start as u64 + 1..).zip(&all[start..end]) {
            lines.line(number, line)?;
        }
        lines.flush()?;
    }
    Ok(())
}

/// The line index and title of each heading. Lines inside code blocks and front matter do not count.
fn headings<'t>(lines: &[&'t str]) -> Vec<(usize, &'t str)> {
    let mut found = Vec::new();
    let mut fence: Option<&str> = None;
    let mut start = 0;
    if lines.first().is_some_and(|line| line.trim_end() == "---")
        && let Some(end) = lines[1..]
            .iter()
            .position(|line| matches!(line.trim_end(), "---" | "..."))
    {
        start = end + 2;
    }
    // The line above, when an underline could turn it into a heading.
    let mut above: Option<usize> = None;
    for (index, line) in lines.iter().enumerate().skip(start) {
        let body = line.trim();
        let indented = line.starts_with("    ") || line.starts_with('\t');
        if let Some(open) = fence {
            // A block ends with at least as many of the same marks, and nothing after them.
            let mark = &open[..1];
            if body.starts_with(open) && body.trim_start_matches(mark).is_empty() {
                fence = None;
            }
            continue;
        }
        let marks = body.len() - body.trim_start_matches(['`', '~']).len();
        if marks >= 3 && !indented {
            fence = Some(&body[..marks]);
            above = None;
            continue;
        }
        let level = body.len() - body.trim_start_matches('#').len();
        let rest = &body[level..];
        if (1..=6).contains(&level)
            && !indented
            && (rest.is_empty() || rest.starts_with([' ', '\t']))
        {
            found.push((index, rest.trim().trim_end_matches('#').trim_end()));
            above = None;
            continue;
        }
        let underline = !body.is_empty()
            && !indented
            && (body.bytes().all(|b| b == b'=') || body.bytes().all(|b| b == b'-'));
        if let Some(title) = above.filter(|_| underline) {
            found.push((title, lines[title].trim()));
            above = None;
            continue;
        }
        let plain = !body.is_empty() && !indented && !body.starts_with(['-', '*', '+', '>', '|']);
        above = plain.then_some(index);
    }
    found
}

pub fn csv(input: impl Read + Seek, limits: &Limits, out: &mut Out<'_>) -> Result<()> {
    let text = load(input, limits, out)?;
    let mut rest = text.as_str();
    let mut row = 0;
    let mut separator = separator(rest);
    // Excel's own way to name the separator. It does not count as a row there either.
    if let Some(line) = rest.lines().next()
        && let Some(named) = line.strip_prefix("sep=")
        && let &[byte] = named.as_bytes()
        && byte.is_ascii_punctuation() | (byte == b'\t')
    {
        separator = byte;
        rest = rest[line.len()..].trim_start_matches('\n');
    }
    let mut quotes = true;
    let mut fields = String::new();
    while !rest.is_empty() {
        row += 1;
        fields.clear();
        let mut end = record(rest, separator, quotes, &mut fields);
        if end.is_none() {
            // A quote that never closes would swallow the rest of the file: read it as a plain mark.
            quotes = false;
            fields.clear();
            end = record(rest, separator, quotes, &mut fields);
        }
        // Empty first fields stay, so that each value keeps its column.
        out.part(&Place::Row { row }, &fields)?;
        rest = &rest[end.unwrap_or(rest.len())..];
    }
    Ok(())
}

/// Reads one row into `fields`, separated by tabs, and returns its length with the line break.
/// `None` when a quoted field never ends.
fn record(text: &str, separator: u8, quotes: bool, fields: &mut String) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    loop {
        if quotes && bytes.get(at) == Some(&b'"') {
            at += 1;
            loop {
                let close = at + text[at..].find('"')?;
                push_words(fields, &text[at..close]);
                at = close + 1;
                if bytes.get(at) != Some(&b'"') {
                    break;
                }
                fields.push('"');
                at += 1;
            }
        }
        // The rest of the field. After a closing quote this is normally empty.
        let end = bytes[at..]
            .iter()
            .position(|&byte| byte == separator || byte == b'\n')
            .map_or(bytes.len(), |length| at + length);
        push_words(fields, &text[at..end]);
        match bytes.get(end) {
            Some(b'\n') => return Some(end + 1),
            Some(_) => {
                fields.push('\t');
                at = end + 1;
            }
            None => return Some(end),
        }
    }
}

/// A row is handed over as one line with tabs between the fields, so both become spaces inside one.
fn push_words(fields: &mut String, text: &str) {
    fields.extend(
        text.chars()
            .map(|c| if matches!(c, '\n' | '\t') { ' ' } else { c }),
    );
}

/// The separator that gives the first rows the same number of fields. A comma comes last, because
/// files separated by semicolons often have decimal commas.
fn separator(text: &str) -> u8 {
    let rows: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(10)
        .collect();
    let count = |line: &str, separator: u8| {
        let mut quoted = false;
        line.bytes()
            .filter(|&byte| {
                quoted ^= byte == b'"';
                byte == separator && !quoted
            })
            .count()
    };
    b"\t;|,"
        .iter()
        .copied()
        .find(|&separator| {
            let first = rows.first().map_or(0, |line| count(line, separator));
            first > 0 && rows.iter().all(|line| count(line, separator) == first)
        })
        .unwrap_or(b',')
}
