//! Excel files, one piece per row. Shows stored values: formulas are never calculated, only the result
//! that was saved with them is read.

use crate::guard::{Result, Source};
use crate::out::{Out, PIECE_MAX, short};
use crate::package::{MAX_RECORDS, Package};
use crate::types::{Limits, Place, Reason};
use crate::xml::{Node, Xml};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

/// Repeated texts are stored once and must be held in memory while the sheets are read.
const MAX_SHARED: usize = 256 << 20;

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut package = Package::open(source, limits, out.guard)?;
    let main = package.main_part("workbook")?;
    let relations = package.relations(&main)?;
    let (sheets, dates_from_1904) = sheets(package.small_xml(&main)?.ok_or(Reason::Damaged)?)?;

    let path_of = |kind: &str| {
        relations
            .values()
            .find(|relation| relation.kind == kind)
            .map(|relation| relation.path.clone())
    };
    let mut book = Book {
        dates_from_1904,
        ..Book::default()
    };
    if let Some(path) = path_of("sharedStrings")
        && let Some(xml) = package.xml(&path)?
    {
        book.shared = shared_texts(xml)?;
    }
    if let Some(path) = path_of("styles")
        && let Some(xml) = package.small_xml(&path)?
    {
        book.formats = cell_formats(xml)?;
    }

    let mut seen = HashSet::new();
    for (name, id) in sheets {
        // A chart on its own sheet has no rows.
        let Some(relation) = relations.get(&id) else {
            out.summary.skipped += 1;
            continue;
        };
        if relation.kind != "worksheet" || !seen.insert(relation.path.as_str()) {
            continue;
        }
        let result = match package.xml(&relation.path) {
            Ok(Some(xml)) => rows(xml, &book, short(&name), out),
            Ok(None) => Err(Reason::Damaged.into()),
            Err(stop) => Err(stop),
        };
        if !package.tolerate(result)? {
            out.summary.skipped += 1;
        }
    }
    Ok(())
}

/// Names and relationship IDs of the sheets in their order, and whether dates count from 1904.
fn sheets(mut xml: Xml<'_>) -> Result<(Vec<(String, String)>, bool)> {
    let mut sheets = Vec::new();
    let mut from_1904 = false;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "sheet" => {
                    if let (Some(name), Some(id)) = (tag.get("name"), tag.relation()) {
                        sheets.push((name, id));
                    }
                    if sheets.len() > MAX_RECORDS {
                        return Err(Reason::Hostile.into());
                    }
                }
                "workbookPr" => from_1904 = tag.get("date1904").is_some() && tag.is_on("date1904"),
                _ => {}
            },
            Node::End => return Ok((sheets, from_1904)),
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct Book {
    pub shared: Shared,
    pub formats: Vec<Format>,
    pub dates_from_1904: bool,
}

/// All shared texts in one block, which takes far less memory than millions of small ones.
#[derive(Default)]
pub struct Shared {
    text: String,
    ends: Vec<u32>,
}

impl Shared {
    pub fn push(&mut self, text: &str) -> Result<()> {
        self.text.push_str(text);
        self.end()
    }

    fn end(&mut self) -> Result<()> {
        self.ends.push(self.text.len() as u32);
        if self.text.len() + self.ends.len() * 4 > MAX_SHARED {
            return Err(Reason::TooLarge.into());
        }
        Ok(())
    }

    fn get(&self, index: usize) -> Option<&str> {
        let end = *self.ends.get(index)? as usize;
        let start = match index {
            0 => 0,
            _ => self.ends[index - 1] as usize,
        };
        self.text.get(start..end)
    }
}

fn shared_texts(mut xml: Xml<'_>) -> Result<Shared> {
    let mut shared = Shared::default();
    let mut in_text = false;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "t" => in_text = true,
                // How to pronounce Japanese text; not part of it.
                "rPh" => xml.skip()?,
                _ => {}
            },
            Node::Text(text) if in_text => {
                shared.text.push_str(&text);
                if shared.text.len() + shared.ends.len() * 4 > MAX_SHARED {
                    return Err(Reason::TooLarge.into());
                }
            }
            Node::Text(_) => {}
            Node::Close(name) => match name.as_str() {
                "t" => in_text = false,
                "si" => shared.end()?,
                _ => {}
            },
            Node::End => return Ok(shared),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Plain,
    Date,
    Time,
    DateTime,
}

/// For each cell format, whether its numbers are dates.
fn cell_formats(mut xml: Xml<'_>) -> Result<Vec<Format>> {
    let mut custom = HashMap::new();
    let mut formats = Vec::new();
    let mut in_cells = false;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "numFmt" => {
                    if let (Some(id), Some(code)) = (tag.get("numFmtId"), tag.get("formatCode")) {
                        custom.insert(id, format_of(&code));
                    }
                }
                "cellXfs" => in_cells = true,
                "xf" if in_cells => {
                    let id = tag.get("numFmtId").unwrap_or_default();
                    formats.push(match custom.get(&id) {
                        Some(&format) => format,
                        None => built_in_format(id.parse().unwrap_or(0)),
                    });
                }
                _ => {}
            },
            Node::Close(name) if name == "cellXfs" => in_cells = false,
            Node::End => return Ok(formats),
            _ => {}
        }
        if formats.len() + custom.len() > MAX_RECORDS {
            return Err(Reason::Hostile.into());
        }
    }
}

/// Formats that every program knows by number.
pub fn built_in_format(id: u32) -> Format {
    match id {
        14..=17 => Format::Date,
        18..=21 | 45..=47 => Format::Time,
        22 => Format::DateTime,
        // The same built-in dates in East Asian versions.
        27..=31 | 36 | 50..=58 => Format::Date,
        32..=35 => Format::Time,
        _ => Format::Plain,
    }
}

/// Reads a format such as `dd/mm/yyyy hh:mm`. Text in quotes, colours in brackets and characters
/// after a backslash are not part of the pattern.
pub fn format_of(code: &str) -> Format {
    let (mut day, mut hour, mut month) = (false, false, false);
    let mut characters = code.chars();
    while let Some(character) = characters.next() {
        match character.to_ascii_lowercase() {
            '"' => {
                characters.by_ref().find(|&c| c == '"');
            }
            '[' => {
                let inside: String = characters.by_ref().take_while(|&c| c != ']').collect();
                // `[h]` counts hours beyond a day.
                hour |= matches!(
                    inside.to_ascii_lowercase().as_str(),
                    "h" | "hh" | "m" | "mm" | "s" | "ss"
                );
            }
            '\\' | '_' | '*' => {
                characters.next();
            }
            // Only the first of up to four sections, which is the one for positive numbers.
            ';' => break,
            'd' | 'y' => day = true,
            'h' | 's' => hour = true,
            // Months or minutes, depending on what stands around it.
            'm' => month = true,
            _ => {}
        }
    }
    match (day || (month && !hour), hour) {
        (true, true) => Format::DateTime,
        (true, false) => Format::Date,
        (false, true) => Format::Time,
        (false, false) => Format::Plain,
    }
}

fn rows(mut xml: Xml<'_>, book: &Book, sheet: String, out: &mut Out<'_>) -> Result<()> {
    let mut place = Place::SheetRow { sheet, row: 0 };
    let mut line = Cells::default();
    let mut last = 0_u64;
    let mut column = 0;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "row" => {
                    column = 0;
                    // The number may be left out, which means "the next one".
                    let number = tag.get("r").and_then(|r| r.parse().ok());
                    last = number.unwrap_or(last.saturating_add(1));
                    if let Place::SheetRow { row, .. } = &mut place {
                        *row = last;
                    }
                    line.clear();
                }
                "c" => {
                    let kind = tag.get("t").unwrap_or_default();
                    let format = tag
                        .get("s")
                        .and_then(|s| s.parse::<usize>().ok())
                        .and_then(|s| book.formats.get(s).copied())
                        .unwrap_or(Format::Plain);
                    // Empty cells are often left out of the file, so each one says where it is.
                    column = tag.get("r").and_then(|r| column_of(&r)).unwrap_or(column);
                    let value = cell(&mut xml)?;
                    add_cell(&value, &kind, format, book, &place, column, &mut line, out)?;
                    column += 1;
                }
                _ => {}
            },
            Node::Close(name) if name == "row" => out.part(&place, &line.text)?,
            Node::End => return Ok(()),
            _ => {}
        }
    }
}

/// Counted from 0: "AB12" is in column 27.
fn column_of(reference: &str) -> Option<usize> {
    let letters = reference.bytes().take_while(u8::is_ascii_alphabetic);
    let number = letters.take(4).fold(0, |number, letter| {
        number * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1
    });
    number.checked_sub(1).filter(|column| *column < COLUMNS)
}

/// The most columns that a sheet can have.
const COLUMNS: usize = 16_384;

/// The row that is being put together.
#[derive(Default)]
pub struct Cells {
    pub text: String,
    /// How many tabs are in it.
    tabs: usize,
}

impl Cells {
    pub fn clear(&mut self) {
        self.text.clear();
        self.tabs = 0;
    }
}

/// Adds one cell to the row that is being put together. The tabs before it say which column it is in, so that a
/// value never comes to stand under another heading.
#[allow(clippy::too_many_arguments)]
pub fn add_cell(
    value: &str,
    kind: &str,
    format: Format,
    book: &Book,
    place: &Place,
    column: usize,
    cells: &mut Cells,
    out: &mut Out<'_>,
) -> Result<()> {
    let line = &mut cells.text;
    let before = line.len();
    // Two cells that claim one place stay apart.
    let missing = column.min(COLUMNS).saturating_sub(cells.tabs);
    let missing = missing.max(usize::from(before > 0));
    line.extend(std::iter::repeat_n('\t', missing));
    let start = line.len();
    show(value, kind, format, book, line);
    if line.len() == start {
        line.truncate(before);
        return Ok(());
    }
    cells.tabs += missing;
    // Every cell can point at the same long text, so a row may not grow without end.
    if line.len() > 4 * PIECE_MAX {
        out.part(place, line)?;
        cells.clear();
    }
    Ok(())
}

/// The stored value of a cell, or its own text. Reads to the end of the cell.
fn cell(xml: &mut Xml<'_>) -> Result<String> {
    let mut value = String::new();
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "v" | "t" => value.push_str(&xml.text()?),
                "f" | "rPh" => xml.skip()?,
                _ => {}
            },
            Node::Close(name) if name == "c" => return Ok(value),
            Node::End => return Ok(value),
            _ => {}
        }
    }
}

fn show(value: &str, kind: &str, format: Format, book: &Book, line: &mut String) {
    let text = match kind {
        "s" => value
            .trim()
            .parse()
            .ok()
            .and_then(|index| book.shared.get(index))
            .unwrap_or_default(),
        "b" => match value.trim() {
            "0" => "FALSE",
            "1" => "TRUE",
            other => other,
        },
        "" | "n" => {
            let value = value.trim();
            match value.parse::<f64>() {
                Ok(number) => line.push_str(&show_number(value, number, format, book)),
                Err(_) => line.push_str(value),
            }
            return;
        }
        _ => value,
    };
    // `_x000D_` is how the format writes a carriage return.
    let text = text.trim().replace("_x000D_", "");
    line.extend(
        text.chars()
            .map(|c| if c == '\n' || c == '\t' { ' ' } else { c }),
    );
}

fn show_number(raw: &str, number: f64, format: Format, book: &Book) -> String {
    let date = match format {
        Format::Plain => None,
        _ => show_date(number, format, book.dates_from_1904),
    };
    date.unwrap_or_else(|| {
        let size = number.abs();
        // The file may hold 0.10000000000000001 for 0.1. Very large and very small numbers would
        // become hundreds of digits, so those stay as they were written.
        if size == 0.0 || (1e-6..1e18).contains(&size) {
            number.to_string()
        } else {
            raw.to_owned()
        }
    })
}

/// Dates are counted in days. `None` when the number is no date that Excel would show.
fn show_date(number: f64, format: Format, from_1904: bool) -> Option<String> {
    // 31 December 9999, the last day Excel knows.
    if !(0.0..2_958_466.0).contains(&number) {
        return None;
    }
    let seconds = (number * 86_400.0).round() as i64;
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
    let time = |hour| {
        if second == 0 {
            format!("{hour:02}:{minute:02}")
        } else {
            format!("{hour:02}:{minute:02}:{second:02}")
        }
    };
    if format == Format::Time {
        return Some(time(hour + days * 24));
    }
    let since_1970 = if from_1904 {
        days - 24_107
    } else if days >= 61 {
        days - 25_569
    } else if days == 60 {
        // Excel believes that 1900 was a leap year and shows this day.
        return Some("1900-02-29".to_owned());
    } else if days >= 1 {
        days - 25_568
    } else {
        return Some(time(hour));
    };
    let date = calendar(since_1970);
    // A date format often hides a time that is there; do not lose it.
    Some(if format == Format::DateTime || rest != 0 {
        format!("{date} {}", time(hour))
    } else {
        date
    })
}

/// Days since 1 January 1970 as year, month and day (Howard Hinnant's `civil_from_days`).
fn calendar(days: i64) -> String {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_told_apart() {
        for (code, expected) in [
            ("General", Format::Plain),
            ("#,##0.00", Format::Plain),
            ("0.00E+00", Format::Plain),
            ("0 \"days\"", Format::Plain),
            ("[Red]0;[Blue]d", Format::Plain),
            ("0\\d", Format::Plain),
            ("dd/mm/yyyy", Format::Date),
            ("mmm\\-yy", Format::Date),
            ("mmmm", Format::Date),
            ("[$-409]d\\-mmm\\-yy;@", Format::Date),
            ("h:mm AM/PM", Format::Time),
            ("[h]:mm:ss", Format::Time),
            ("[mm]:ss", Format::Time),
            ("yyyy-mm-dd hh:mm", Format::DateTime),
        ] {
            assert_eq!(format_of(code), expected, "{code}");
        }
    }

    #[test]
    fn dates_match_excel() {
        let date = |number| show_date(number, Format::Date, false).unwrap();
        assert_eq!(date(1.0), "1900-01-01");
        assert_eq!(date(59.0), "1900-02-28");
        assert_eq!(date(60.0), "1900-02-29");
        assert_eq!(date(61.0), "1900-03-01");
        assert_eq!(date(25_569.0), "1970-01-01");
        assert_eq!(date(45_351.0), "2024-02-29");
        assert_eq!(date(2_958_465.0), "9999-12-31");
        assert_eq!(date(45_351.5), "2024-02-29 12:00");
        assert_eq!(show_date(0.0, Format::Date, true).unwrap(), "1904-01-01");
        assert_eq!(show_date(1.5, Format::Time, false).unwrap(), "36:00");
        assert_eq!(show_date(-1.0, Format::Date, false), None);
        assert_eq!(show_date(f64::NAN, Format::Date, false), None);
    }

    #[test]
    fn numbers_are_readable() {
        let show =
            |raw: &str| show_number(raw, raw.parse().unwrap(), Format::Plain, &Book::default());
        assert_eq!(show("0.10000000000000001"), "0.1");
        assert_eq!(show("1200"), "1200");
        assert_eq!(show("-3.50"), "-3.5");
        assert_eq!(show("1E+300"), "1E+300");
    }
}
