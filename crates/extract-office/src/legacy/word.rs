//! `.doc`: one long run of characters, with tables that say where paragraphs and formatting apply.

use super::{Bytes, Ole};
use crate::guard::{Result, Source};
use crate::out::{Out, PIECE_MAX};
use crate::types::{Limits, NoteKind, Place, Reason};
use crate::word::Story;
use encoding_rs::WINDOWS_1252;
use std::io::{Read, Seek};
use std::ops::Range;

/// Characters read before the time limit is checked again.
const CHECK_EVERY: usize = 1 << 16;
/// Word splits the text once for each edit since the last full save, so real files have few.
const MAX_PIECES: usize = 1_000_000;

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut ole = Ole::open(source, limits, out.guard)?;
    if !ole.has("WordDocument") {
        return Err(Reason::WrongType.into());
    }
    let text = ole.stream("WordDocument")?;
    let text = Bytes(&text);
    if text.u16(0)? != 0xa5ec {
        // Word 6 and 95 have other marks here.
        return Err(Reason::Unsupported.into());
    }
    let flags = text.u16(10)?;
    if flags & 0x0100 != 0 {
        return Err(Reason::PasswordProtected.into());
    }
    if text.u16(2)? < 0xc1 {
        return Err(Reason::Unsupported.into());
    }
    let name = if flags & 0x0200 != 0 {
        "1Table"
    } else {
        "0Table"
    };
    let table = ole.stream(name)?;
    let table = Bytes(&table);
    // Position and length of numbered blocks in the table stream.
    let block = |index: usize| -> Result<Bytes<'_>> {
        let at = 154 + index * 8;
        Ok(Bytes(table.slice(text.size(at)?, text.size(at + 4)?)?))
    };

    let headings = heading_styles(block(1)?).unwrap_or_default();
    let document = Document {
        text,
        pieces: pieces(block(33)?)?,
        paragraphs: runs(text, block(13)?, |page, at| paragraph(page, at, &headings))?,
        deleted: runs(text, block(12)?, is_deleted)?,
    };

    // The lengths of the flows of text, which follow each other in this order.
    let mut at = 0_usize;
    let mut flow = |index: usize| -> Result<Range<usize>> {
        let start = at;
        at = at
            .checked_add(text.size(76 + index * 4)?)
            .ok_or(Reason::Damaged)?;
        Ok(start..at)
    };
    let main = flow(0)?;
    let footnotes = flow(1)?;
    let headers = flow(2)?;
    flow(3)?;
    let comments = flow(4)?;
    let endnotes = flow(5)?;
    let boxes = flow(6)?;
    let header_boxes = flow(7)?;

    let body = Place::Section {
        heading: None,
        paragraph: 1,
    };
    document.flow(main, body, out)?;
    for (kind, range) in headers_and_footers(block(11)?, headers) {
        document.flow(range, Place::Note(kind), out)?;
    }
    for (kind, range) in [
        (NoteKind::Footnote, footnotes),
        (NoteKind::Endnote, endnotes),
        (NoteKind::Comment, comments),
        (NoteKind::TextBox, boxes),
        (NoteKind::TextBox, header_boxes),
    ] {
        document.flow(range, Place::Note(kind), out)?;
    }
    Ok(())
}

/// Characters `from..to` lie together in the file from byte `at`.
struct Piece {
    from: usize,
    to: usize,
    at: usize,
    /// One byte for each character instead of two.
    narrow: bool,
}

fn pieces(block: Bytes<'_>) -> Result<Vec<Piece>> {
    let mut at = 0;
    while block.u8(at)? == 1 {
        at += 3 + usize::from(block.u16(at + 1)?);
    }
    if block.u8(at)? != 2 {
        return Err(Reason::Damaged.into());
    }
    let list = Bytes(block.slice(at + 5, block.size(at + 1)?)?);
    let count = list.0.len().saturating_sub(4) / 12;
    if count > MAX_PIECES {
        return Err(Reason::Hostile.into());
    }
    let mut found: Vec<Piece> = Vec::with_capacity(count);
    for index in 0..count {
        let place = list.size((count + 1) * 4 + index * 8 + 2)?;
        let narrow = place & 0x4000_0000 != 0;
        let place = place & 0x3fff_ffff;
        let piece = Piece {
            from: list.size(index * 4)?,
            to: list.size(index * 4 + 4)?,
            at: if narrow { place / 2 } else { place },
            narrow,
        };
        let before = found.last().map_or(0, |piece| piece.to);
        if piece.from != before || piece.to < piece.from {
            return Err(Reason::Damaged.into());
        }
        found.push(piece);
    }
    Ok(found)
}

/// Formatting for bytes `from..to` of the text.
struct Run<T> {
    from: usize,
    to: usize,
    value: T,
}

/// Reads formatting, which is spread over pages of 512 bytes inside the text stream. `parse` gets a
/// page and the number of the run on it, and returns nothing for formatting that does not matter.
fn runs<T>(
    text: Bytes<'_>,
    block: Bytes<'_>,
    parse: impl Fn(Bytes<'_>, usize) -> Option<T>,
) -> Result<Vec<Run<T>>> {
    let count = block.0.len().saturating_sub(4) / 8;
    // Each page is listed once.
    if count > text.0.len() / 512 + 1 {
        return Err(Reason::Hostile.into());
    }
    let mut found = Vec::new();
    for index in 0..count {
        let page = block.size((count + 1) * 4 + index * 4)? & 0x3f_ffff;
        // Without its formatting the text can still be read.
        let Ok(page) = text.slice(page * 512, 512) else {
            continue;
        };
        let page = Bytes(page);
        for run in 0..usize::from(page.u8(511)?) {
            let (Ok(from), Ok(to)) = (page.size(run * 4), page.size(run * 4 + 4)) else {
                break;
            };
            if let Some(value) = parse(page, run) {
                found.push(Run { from, to, value });
            }
        }
    }
    found.sort_by_key(|run| run.from);
    Ok(found)
}

fn find<T>(runs: &[Run<T>], at: usize) -> Option<&T> {
    let index = runs.partition_point(|run| run.from <= at).checked_sub(1)?;
    let run = &runs[index];
    (at < run.to).then_some(&run.value)
}

#[derive(Clone, Copy, Default)]
struct Paragraph {
    heading: bool,
    in_table: bool,
    /// The mark at the end of a table row, which has no text of its own.
    row_end: bool,
}

fn paragraph(page: Bytes<'_>, run: usize, headings: &[bool]) -> Option<Paragraph> {
    let count = usize::from(page.u8(511).ok()?);
    let at = usize::from(page.u8((count + 1) * 4 + run * 13).ok()?) * 2;
    if at == 0 {
        return None;
    }
    let (at, length) = match usize::from(page.u8(at).ok()?) {
        0 => (at + 2, usize::from(page.u8(at + 1).ok()?) * 2),
        words => (at + 1, words * 2 - 1),
    };
    let settings = Bytes(page.slice(at, length).ok()?);
    let is_heading = |style: u16| headings.get(usize::from(style)).copied().unwrap_or(false);
    let mut paragraph = Paragraph {
        heading: is_heading(settings.u16(0).ok()?),
        ..Paragraph::default()
    };
    each_setting(Bytes(&settings.0[2..]), |code, value| match code {
        0x2640 => paragraph.heading = value.u8(0).is_ok_and(|level| level < 9),
        0x4600 => paragraph.heading = value.u16(0).is_ok_and(is_heading),
        0x2416 => paragraph.in_table = value.u8(0).is_ok_and(|on| on != 0),
        0x2417 | 0x244c => paragraph.row_end |= value.u8(0).is_ok_and(|on| on != 0),
        _ => {}
    });
    Some(paragraph)
}

/// Text that a tracked change has removed.
fn is_deleted(page: Bytes<'_>, run: usize) -> Option<()> {
    let count = usize::from(page.u8(511).ok()?);
    let at = usize::from(page.u8((count + 1) * 4 + run).ok()?) * 2;
    if at == 0 {
        return None;
    }
    let settings = page.slice(at + 1, page.u8(at).ok()?.into()).ok()?;
    let mut deleted = false;
    each_setting(Bytes(settings), |code, value| {
        if code == 0x0800 {
            deleted = value.u8(0).is_ok_and(|on| on != 0);
        }
    });
    deleted.then_some(())
}

fn each_setting<'b>(list: Bytes<'b>, mut use_setting: impl FnMut(u16, Bytes<'b>)) {
    let mut at = 0;
    while let Ok(code) = list.u16(at) {
        at += 2;
        let length = match code >> 13 {
            0 | 1 => 1,
            2 | 4 | 5 => 2,
            3 => 4,
            7 => 3,
            _ if code == 0xd608 => match list.u16(at) {
                Ok(length) => usize::from(length) + 1,
                Err(_) => return,
            },
            _ => match list.u8(at) {
                Ok(length) => usize::from(length) + 1,
                Err(_) => return,
            },
        };
        let Ok(value) = list.slice(at, length) else {
            return;
        };
        use_setting(code, Bytes(value));
        at += length;
    }
}

/// Which style numbers make a paragraph a heading.
fn heading_styles(sheet: Bytes<'_>) -> Result<Vec<bool>> {
    let mut at = 2 + usize::from(sheet.u16(0)?);
    let count = usize::from(sheet.u16(2)?);
    // Whether it is a heading, and the style it is based on.
    let mut styles = Vec::with_capacity(count);
    for _ in 0..count {
        let Ok(length) = sheet.u16(at) else { break };
        let style = Bytes(sheet.slice(at + 2, length.into()).unwrap_or_default());
        styles.push(match (style.u16(0), style.u16(2)) {
            (Ok(id), Ok(parent)) => (matches!(id & 0xfff, 1..=9 | 62), usize::from(parent >> 4)),
            _ => (false, 0xfff),
        });
        at += 2 + usize::from(length).next_multiple_of(2);
    }
    Ok((0..styles.len())
        .map(|style| {
            let mut style = style;
            // Styles can point at each other in a circle.
            for _ in 0..20 {
                match styles.get(style) {
                    Some((true, _)) => return true,
                    Some((false, parent)) => style = *parent,
                    None => break,
                }
            }
            false
        })
        .collect())
}

/// Every section has six: headers for even, odd and first pages, and the same for footers. The first
/// six are separator lines for footnotes.
fn headers_and_footers(block: Bytes<'_>, flow: Range<usize>) -> Vec<(NoteKind, Range<usize>)> {
    let count = (block.0.len() / 4).saturating_sub(2);
    (6..count)
        .filter_map(|index| {
            let kind = match index % 6 {
                0 | 1 | 4 => NoteKind::Header,
                _ => NoteKind::Footer,
            };
            let from = flow.start.checked_add(block.size(index * 4).ok()?)?;
            let to = flow.start.checked_add(block.size(index * 4 + 4).ok()?)?;
            (from < to && to <= flow.end).then_some((kind, from..to))
        })
        .collect()
}

struct Document<'b> {
    text: Bytes<'b>,
    pieces: Vec<Piece>,
    paragraphs: Vec<Run<Paragraph>>,
    deleted: Vec<Run<()>>,
}

impl Document<'_> {
    fn flow(&self, range: Range<usize>, place: Place, out: &mut Out<'_>) -> Result<()> {
        let guard = out.guard;
        let mut story = Story::new(out, place);
        let mut text = String::new();
        let mut number = 1;
        // One entry for each open field: true until its code ends and its visible result begins.
        let mut fields: Vec<bool> = Vec::new();
        let mut high = None;
        let first = self.pieces.partition_point(|piece| piece.to <= range.start);
        for piece in &self.pieces[first..] {
            if piece.from >= range.end {
                break;
            }
            let width = if piece.narrow { 1 } else { 2 };
            let from = piece.from.max(range.start);
            let to = piece.to.min(range.end);
            let start = piece.at + (from - piece.from) * width;
            let bytes = Bytes(self.text.slice(start, (to - from) * width)?);
            for index in 0..to - from {
                if index % CHECK_EVERY == 0 {
                    guard.check()?;
                }
                let at = start + index * width;
                let character = if piece.narrow {
                    let byte = [bytes.0[index]];
                    let (decoded, _) = WINDOWS_1252.decode_without_bom_handling(&byte);
                    decoded.chars().next().unwrap_or_default()
                } else {
                    let unit = bytes.u16(index * 2)?;
                    match char::decode_utf16(high.take().into_iter().chain([unit])).last() {
                        Some(Ok(character)) => character,
                        _ => {
                            // The first half of a pair waits for the second.
                            high = Some(unit).filter(|unit| (0xd800..0xdc00).contains(unit));
                            continue;
                        }
                    }
                };
                match character {
                    '\r' | '\u{7}' | '\u{c}' => {
                        let settings = find(&self.paragraphs, at).copied().unwrap_or_default();
                        let cell = character == '\u{7}';
                        if cell && settings.row_end {
                            story.end_row()?;
                        } else if cell || settings.in_table {
                            story.cell_paragraph(&text, number)?;
                            if cell {
                                story.end_cell();
                            }
                        } else {
                            story.paragraph(&text, number, settings.heading)?;
                        }
                        text.clear();
                        number += 1;
                        continue;
                    }
                    '\u{13}' => fields.push(true),
                    '\u{14}' => {
                        if let Some(code) = fields.last_mut() {
                            *code = false;
                        }
                    }
                    '\u{15}' => {
                        fields.pop();
                    }
                    _ if fields.contains(&true) || find(&self.deleted, at).is_some() => {}
                    '\u{b}' => text.push('\n'),
                    '\u{1e}' => text.push('-'),
                    '\t' => text.push('\t'),
                    // Marks for pictures, notes and the like.
                    character if character.is_control() => {}
                    character => text.push(character),
                }
                if fields.len() > 100 {
                    return Err(Reason::Hostile.into());
                }
                if text.len() > 4 * PIECE_MAX {
                    story.add(&text, number);
                    story.flush()?;
                    text.clear();
                }
            }
        }
        story.paragraph(&text, number, false)?;
        story.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_every_length_are_stepped_over() {
        let list = [
            0x03, 0x24, 9, // one byte
            0x00, 0x46, 5, 0, // two
            0x12, 0x64, 1, 2, 3, 4, // four
            0x00, 0xe0, 1, 2, 3, // three
            0x0d, 0xc6, 2, 8, 8, // its own length
            0x08, 0xd6, 3, 0, 8, 8, // the one with a longer length
            0x17, 0x24, 1,
        ];
        let mut codes = Vec::new();
        each_setting(Bytes(&list), |code, _| codes.push(code));
        assert_eq!(
            codes,
            [0x2403, 0x4600, 0x6412, 0xe000, 0xc60d, 0xd608, 0x2417]
        );
    }
}
