//! `.xls`: a list of small records, one for each cell.

use super::{Bytes, Ole, latin1, utf16};
use crate::excel::{Book, Cells, Format, Shared, add_cell, built_in_format, format_of};
use crate::guard::{Result, Source};
use crate::out::{Out, short};
use crate::types::{Limits, Place, Reason};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

const BEGIN: u16 = 0x0809;
const END: u16 = 0x000a;
const CONTINUE: u16 = 0x003c;
const FORMULA: u16 = 0x0006;

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut ole = Ole::open(source, limits, out.guard)?;
    if !ole.has("Workbook") {
        // Excel 5 and 95 call it "Book".
        let old = ole.has("Book");
        return Err(if old {
            Reason::Unsupported
        } else {
            Reason::WrongType
        }
        .into());
    }
    let stream = ole.stream("Workbook")?;
    let stream = Bytes(&stream);
    let (book, sheets) = globals(stream, out)?;
    let mut seen = HashSet::new();
    for (name, at) in sheets {
        if !seen.insert(at) {
            continue;
        }
        match rows(stream, at, &book, short(&name), out) {
            Err(stop) if stop == Reason::Damaged.into() => out.summary.skipped += 1,
            result => result?,
        }
    }
    Ok(())
}

struct Record<'b> {
    kind: u16,
    data: Bytes<'b>,
    /// Where the next record starts.
    next: usize,
}

fn record(stream: Bytes<'_>, at: usize) -> Result<Record<'_>> {
    let length = usize::from(stream.u16(at + 2)?);
    Ok(Record {
        kind: stream.u16(at)?,
        data: Bytes(stream.slice(at + 4, length)?),
        next: at + 4 + length,
    })
}

/// The part that all sheets share. Returns the sheets as names and positions, in their order.
fn globals(stream: Bytes<'_>, out: &Out<'_>) -> Result<(Book, Vec<(String, usize)>)> {
    let mut book = Book::default();
    let mut sheets = Vec::new();
    let mut custom = HashMap::new();
    let mut formats = Vec::new();
    let first = record(stream, 0)?;
    if first.kind != BEGIN || first.data.u16(0)? != 0x0600 {
        return Err(Reason::Unsupported.into());
    }
    let mut at = first.next;
    loop {
        out.guard.check()?;
        let Record { kind, data, next } = record(stream, at)?;
        at = next;
        match kind {
            END => break,
            0x002f => return Err(Reason::PasswordProtected.into()),
            0x0022 => book.dates_from_1904 = data.u16(0)? != 0,
            // Charts, macros and dialogs have their own type numbers.
            0x0085 if data.u8(5)? == 0 => {
                let name = text(data, 7, usize::from(data.u8(6)?))?;
                sheets.push((name, data.size(0)?));
            }
            0x041e => {
                // Some programs write a length that is too large here, and a format is not worth a file.
                let most =
                    data.0.len().saturating_sub(5) / if data.u8(4)? & 1 != 0 { 2 } else { 1 };
                let code = text(data, 4, most.min(data.u16(2)?.into()))?;
                custom.insert(data.u16(0)?, format_of(&code));
            }
            0x00e0 => formats.push(data.u16(2)?),
            0x00fc => {
                let mut blocks = vec![data.0];
                while let Ok(more) = record(stream, at)
                    && more.kind == CONTINUE
                {
                    blocks.push(more.data.0);
                    at = more.next;
                }
                book.shared = shared(&blocks, out)?;
            }
            _ => {}
        }
    }
    let known = |id| match custom.get(&id) {
        Some(&format) => format,
        None => built_in_format(id.into()),
    };
    book.formats = formats.into_iter().map(known).collect();
    Ok((book, sheets))
}

/// A text of `count` characters whose first byte says how wide they are.
fn text(data: Bytes<'_>, at: usize, count: usize) -> Result<String> {
    Ok(if data.u8(at)? & 1 != 0 {
        utf16(data.slice(at + 1, count * 2)?)
    } else {
        latin1(data.slice(at + 1, count)?)
    })
}

/// Reads across the blocks of one long record.
struct Blocks<'b> {
    blocks: &'b [&'b [u8]],
    at: usize,
}

impl<'b> Blocks<'b> {
    /// Moves on when the current block is used up. Returns true if it did.
    fn settle(&mut self) -> Result<bool> {
        let mut moved = false;
        while self
            .blocks
            .first()
            .is_some_and(|block| self.at >= block.len())
        {
            self.blocks = &self.blocks[1..];
            self.at = 0;
            moved = true;
        }
        if self.blocks.is_empty() {
            return Err(Reason::Damaged.into());
        }
        Ok(moved)
    }

    fn u8(&mut self) -> Result<u8> {
        self.settle()?;
        self.at += 1;
        Ok(self.blocks[0][self.at - 1])
    }

    fn number(&mut self, bytes: u32) -> Result<usize> {
        let mut number = 0;
        for index in 0..bytes {
            number |= usize::from(self.u8()?) << (8 * index);
        }
        Ok(number)
    }

    fn skip(&mut self, mut count: usize) -> Result<()> {
        while count > 0 {
            self.settle()?;
            let step = count.min(self.blocks[0].len() - self.at);
            self.at += step;
            count -= step;
        }
        Ok(())
    }

    fn characters(&mut self, mut count: usize, mut wide: bool) -> Result<String> {
        let mut text = Vec::new();
        while count > 0 {
            // A text that goes on in the next block says there again how wide its characters are.
            if self.settle()? {
                wide = self.u8()? & 1 != 0;
                continue;
            }
            let rest = &self.blocks[0][self.at..];
            let width = if wide { 2 } else { 1 };
            let step = count.min(rest.len() / width);
            if step == 0 {
                return Err(Reason::Damaged.into());
            }
            for unit in rest[..step * width].chunks_exact(width) {
                text.extend([unit[0], unit.get(1).copied().unwrap_or(0)]);
            }
            self.at += step * width;
            count -= step;
        }
        Ok(utf16(&text))
    }
}

fn shared(blocks: &[&[u8]], out: &Out<'_>) -> Result<Shared> {
    let mut input = Blocks { blocks, at: 0 };
    input.skip(4)?;
    let count = input.number(4)?;
    let mut shared = Shared::default();
    for index in 0..count {
        if index % 1024 == 0 {
            out.guard.check()?;
        }
        let length = input.number(2)?;
        let flags = input.u8()?;
        let runs = if flags & 8 != 0 { input.number(2)? } else { 0 };
        let sounds = if flags & 4 != 0 { input.number(4)? } else { 0 };
        shared.push(&input.characters(length, flags & 1 != 0)?)?;
        // Formatting inside the text, and how to pronounce it.
        input.skip(runs * 4)?;
        input.skip(sounds)?;
    }
    Ok(shared)
}

/// A number packed into four bytes.
fn packed_number(value: u32) -> f64 {
    let number = if value & 2 != 0 {
        f64::from(value.cast_signed() >> 2)
    } else {
        f64::from_bits(u64::from(value & !3) << 32)
    };
    if value & 1 != 0 {
        number / 100.0
    } else {
        number
    }
}

fn rows(
    stream: Bytes<'_>,
    start: usize,
    book: &Book,
    sheet: String,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut line = Line {
        place: Place::SheetRow { sheet, row: 0 },
        row: 0,
        text: Cells::default(),
        book,
    };
    let first = record(stream, start)?;
    if first.kind != BEGIN {
        return Err(Reason::Damaged.into());
    }
    let mut at = first.next;
    // Charts lie inside a sheet with their own beginning and end.
    let mut depth = 1;
    // The cell whose formula has a text as its result, which follows in a record of its own.
    let mut formula = None;
    let mut count = 0_u32;
    while depth > 0 {
        count += 1;
        if count.is_multiple_of(1024) {
            out.guard.check()?;
        }
        let Record { kind, data, next } = record(stream, at)?;
        at = next;
        match kind {
            BEGIN => depth += 1,
            END => depth -= 1,
            _ if depth > 1 => {}
            0x00fd => {
                let index = data.u32(6)?.to_string();
                line.cell(data, &index, "s", out)?;
            }
            0x0203 => line.number(data, data.u16(4)?, data.f64(6)?, out)?,
            0x027e => line.number(data, data.u16(4)?, packed_number(data.u32(6)?), out)?,
            0x00bd => {
                // Several numbers next to each other, then the last column.
                for index in 0..data.0.len().saturating_sub(6) / 6 {
                    let format = data.u16(4 + index * 6)?;
                    let number = packed_number(data.u32(6 + index * 6)?);
                    line.number(data, format, number, out)?;
                }
            }
            0x0204 | 0x00d6 => {
                let text = text(data, 8, data.u16(6)?.into())?;
                line.cell(data, &text, "str", out)?;
            }
            0x0205 => {
                let value = data.u8(6)?;
                match (data.u8(7)?, value) {
                    (0, value) => line.cell(data, &value.to_string(), "b", out)?,
                    (_, code) => line.cell(data, error_name(code), "e", out)?,
                }
            }
            FORMULA => {
                formula = None;
                if data.u16(12)? != 0xffff {
                    line.number(data, data.u16(4)?, data.f64(6)?, out)?;
                } else {
                    match data.u8(6)? {
                        0 => formula = Some(data),
                        1 => line.cell(data, &data.u8(8)?.to_string(), "b", out)?,
                        2 => line.cell(data, error_name(data.u8(8)?), "e", out)?,
                        _ => {}
                    }
                }
            }
            0x0207 => {
                if let Some(cell) = formula.take() {
                    // The rest of a very long result, in a record after this one, is left out.
                    let long = usize::from(data.u16(0)?);
                    let width = if data.u8(2)? & 1 != 0 { 2 } else { 1 };
                    let count = long.min(data.0.len().saturating_sub(3) / width);
                    line.cell(cell, &text(data, 2, count)?, "str", out)?;
                }
            }
            _ => {}
        }
    }
    line.flush(out)
}

fn error_name(code: u8) -> &'static str {
    match code {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0f => "#VALUE!",
        0x17 => "#REF!",
        0x1d => "#NAME?",
        0x24 => "#NUM!",
        _ => "#N/A",
    }
}

/// The row that is being put together.
struct Line<'b> {
    place: Place,
    row: u64,
    text: Cells,
    book: &'b Book,
}

impl Line<'_> {
    fn flush(&mut self, out: &mut Out<'_>) -> Result<()> {
        out.part(&self.place, &self.text.text)?;
        self.text.clear();
        Ok(())
    }

    fn number(
        &mut self,
        data: Bytes<'_>,
        format: u16,
        value: f64,
        out: &mut Out<'_>,
    ) -> Result<()> {
        let format = self.book.formats.get(usize::from(format));
        let format = format.copied().unwrap_or(Format::Plain);
        self.add(data, &format!("{value:?}"), "n", format, out)
    }

    fn cell(&mut self, data: Bytes<'_>, value: &str, kind: &str, out: &mut Out<'_>) -> Result<()> {
        self.add(data, value, kind, Format::Plain, out)
    }

    /// `data` is the cell's record, which starts with its row.
    fn add(
        &mut self,
        data: Bytes<'_>,
        value: &str,
        kind: &str,
        format: Format,
        out: &mut Out<'_>,
    ) -> Result<()> {
        let row = u64::from(data.u16(0)?) + 1;
        if row != self.row {
            self.flush(out)?;
            self.row = row;
            if let Place::SheetRow { row: shown, .. } = &mut self.place {
                *shown = row;
            }
        }
        add_cell(
            value,
            kind,
            format,
            self.book,
            &self.place,
            usize::from(data.u16(2)?),
            &mut self.text,
            out,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_numbers() {
        assert_eq!(packed_number(0x3ff0_0000), 1.0);
        assert_eq!(packed_number(0x3ff0_0001), 0.01);
        assert_eq!(packed_number(0x004b_5646), 1_234_321.0);
        assert_eq!(packed_number(0x004b_5647), 12_343.21);
        assert_eq!(packed_number((-5_i32 << 2).cast_unsigned() | 2), -5.0);
    }

    #[test]
    fn a_text_may_change_its_width_in_the_next_block() {
        let first = [0, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, b'a', b'b'];
        let second = [1, 0x05, 0x09, b'd', 0, 1, 0, 0, b'x'];
        let blocks: [&[u8]; 2] = [&first, &second];
        let mut input = Blocks {
            blocks: &blocks,
            at: 0,
        };
        input.skip(8).unwrap();
        let length = input.number(2).unwrap();
        assert_eq!(input.u8().unwrap(), 0);
        assert_eq!(input.characters(length, false).unwrap(), "abअd");
        let length = input.number(2).unwrap();
        assert_eq!(input.u8().unwrap(), 0);
        assert_eq!(input.characters(length, false).unwrap(), "x");
    }
}
