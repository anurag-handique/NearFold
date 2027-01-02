//! Excel sheets. Each sheet gives one table with everything on it, and one for each table that was
//! defined in Excel itself. Shows stored values: formulas are never calculated.

use crate::guard::{Guard, Result, Source};
use crate::out::{Out as Text, short};
use crate::package::{MAX_RECORDS, Package};
use crate::table::{Limits, MAX_COLUMNS, MAX_ROWS, Out, Place, Table};
use crate::types::{Place as TextPlace, Reason};
use crate::values::{Book, Cells, Format, add_cell, built_in_format, format_of};
use crate::xml::{Node, Xml};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    guard: &Guard<'_>,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut package = Package::open(source, &limits.file, guard)?;
    let main = package.main_part("workbook")?;
    let relations = package.relations(&main)?;
    let mut book = Book::default();
    let sheets = sheets(
        package.small_xml(&main)?.ok_or(Reason::Damaged)?,
        &mut book.dates_from_1904,
    )?;
    let path_of = |kind: &str| {
        let mut all = relations.values();
        let found = all.find(|relation| relation.kind == kind);
        found.map(|relation| relation.path.clone())
    };
    if let Some(path) = path_of("sharedStrings")
        && let Some(xml) = package.xml(&path)?
    {
        shared_texts(xml, &mut book)?;
    }
    if let Some(path) = path_of("styles")
        && let Some(xml) = package.small_xml(&path)?
    {
        book.formats = cell_formats(xml)?;
    }

    let mut seen = HashSet::new();
    for (name, id) in sheets {
        let Some(relation) = relations.get(&id) else {
            out.summary.skipped += 1;
            continue;
        };
        // A chart on its own sheet has no cells.
        if relation.kind != "worksheet" || !seen.insert(relation.path.as_str()) {
            continue;
        }
        let mut sheet = Sheet::default();
        let result = match package.xml(&relation.path) {
            Ok(Some(xml)) => cells(xml, &book, limits, guard, out, &mut sheet),
            Ok(None) => Err(Reason::Damaged.into()),
            Err(stop) => Err(stop),
        };
        if !package.tolerate(result)? {
            out.summary.skipped += 1;
            continue;
        }
        let defined = match defined_tables(&mut package, &relation.path) {
            Ok(defined) => defined,
            // The cells are still good.
            Err(stop) => {
                package.tolerate(Err(stop))?;
                Vec::new()
            }
        };
        sheet.hand_over(&short(&name), &defined, out)?;
    }
    Ok(())
}

/// Names and relationship IDs of the sheets in their order.
fn sheets(mut xml: Xml<'_>, from_1904: &mut bool) -> Result<Vec<(String, String)>> {
    let mut sheets = Vec::new();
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
                "workbookPr" => *from_1904 = tag.get("date1904").is_some() && tag.is_on("date1904"),
                _ => {}
            },
            Node::End => return Ok(sheets),
            _ => {}
        }
    }
}

fn shared_texts(mut xml: Xml<'_>, book: &mut Book) -> Result<()> {
    let mut text = String::new();
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "si" => text.clear(),
                "t" => {
                    text.push_str(&xml.text()?);
                    // Excel allows 32,767 characters in a cell.
                    if text.len() > 1 << 20 {
                        return Err(Reason::Hostile.into());
                    }
                }
                // How to pronounce Japanese text; not part of it.
                "rPh" => xml.skip()?,
                _ => {}
            },
            Node::Close(name) if name == "si" => book.shared.push(&text)?,
            Node::End => return Ok(()),
            _ => {}
        }
    }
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
                    let known = custom.get(&id).copied();
                    formats.push(known.unwrap_or_else(|| built_in_format(id.parse().unwrap_or(0))));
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

/// A block of cells, counted from 1, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Range {
    first: (u32, u32),
    last: (u32, u32),
}

impl Range {
    /// Reads `B2:F20` or `B2`.
    fn parse(text: &str) -> Option<Self> {
        let (first, last) = text.split_once(':').unwrap_or((text, text));
        let (first, last) = (position(first)?, position(last)?);
        (first.0 <= last.0 && first.1 <= last.1).then_some(Self { first, last })
    }
}

impl std::fmt::Display for Range {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cell = |(row, column): (u32, u32)| format!("{}{row}", letters(column));
        f.write_str(&cell(self.first))?;
        if self.first != self.last {
            write!(f, ":{}", cell(self.last))?;
        }
        Ok(())
    }
}

/// `C7` as row 7 and column 3. `None` outside what Excel allows.
fn position(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let split = text.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let column = letters.bytes().fold(0, |column, letter| {
        column * 26 + u32::from(letter.to_ascii_uppercase() - b'A') + 1
    });
    let row = digits.parse().ok()?;
    let inside = (1..=MAX_ROWS).contains(&row) && column as usize <= MAX_COLUMNS;
    inside.then_some((row, column))
}

fn letters(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.insert(0, b'A' + (column % 26) as u8);
        column /= 26;
    }
    letters.into_iter().map(char::from).collect()
}

/// The cells that hold something. A sheet can have one cell in each far corner.
#[derive(Default)]
struct Sheet {
    cells: BTreeMap<(u32, u32), String>,
    merged: Vec<Range>,
    /// Cells with a formula but no saved result.
    uncalculated: Vec<(u32, u32)>,
    truncated: bool,
}

fn cells(
    mut xml: Xml<'_>,
    book: &Book,
    limits: &Limits,
    guard: &Guard<'_>,
    out: &Out<'_>,
    sheet: &mut Sheet,
) -> Result<()> {
    let (mut row, mut column) = (0_u32, 0_u32);
    let mut bytes = 0;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "row" => {
                    // A number may be left out, which means "the next one". So for cells.
                    let number = tag.get("r").and_then(|r| r.parse().ok());
                    row = number.unwrap_or(row.saturating_add(1));
                    column = 0;
                }
                "c" => {
                    let own = tag.get("r").and_then(|r| position(&r));
                    (row, column) = own.unwrap_or((row, column.saturating_add(1)));
                    let kind = tag.get("t").unwrap_or_default();
                    let format = tag
                        .get("s")
                        .and_then(|s| s.parse::<usize>().ok())
                        .and_then(|s| book.formats.get(s).copied())
                        .unwrap_or(Format::Plain);
                    let (value, missing) = value(&mut xml)?;
                    let inside = (1..=MAX_ROWS).contains(&row)
                        && (1..=MAX_COLUMNS).contains(&(column as usize));
                    if !inside {
                        continue;
                    }
                    let text = show(&value, &kind, format, book, limits, guard)?;
                    if missing && sheet.uncalculated.len() < MAX_RECORDS {
                        sheet.uncalculated.push((row, column));
                    }
                    if text.is_empty() {
                        continue;
                    }
                    bytes += text.len();
                    if sheet.cells.len() >= out.cells_left() || bytes > out.bytes_left() {
                        sheet.truncated = true;
                        return Ok(());
                    }
                    sheet.cells.insert((row, column), text);
                }
                "mergeCell" => {
                    if let Some(range) = tag.get("ref").and_then(|r| Range::parse(&r))
                        && sheet.merged.len() < MAX_RECORDS
                    {
                        sheet.merged.push(range);
                    }
                }
                _ => {}
            },
            Node::End => return Ok(()),
            _ => {}
        }
    }
}

/// The stored value of a cell or its own text, and whether it has a formula without a saved result.
fn value(xml: &mut Xml<'_>) -> Result<(String, bool)> {
    let mut value = String::new();
    let (mut formula, mut saved) = (false, false);
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "v" | "t" => {
                    // A saved result can be an empty text.
                    saved = true;
                    value.push_str(&xml.text()?);
                }
                "f" => {
                    formula = true;
                    xml.skip()?;
                }
                "rPh" => xml.skip()?,
                _ => {}
            },
            Node::Close(name) if name == "c" => return Ok((value, formula && !saved)),
            Node::End => return Ok((value, formula && !saved)),
            _ => {}
        }
    }
}

/// The same wording as in the text of the file, so that a value found there is found here.
fn show(
    value: &str,
    kind: &str,
    format: Format,
    book: &Book,
    limits: &Limits,
    guard: &Guard<'_>,
) -> Result<String> {
    // The shared function hands a very long value over in pieces.
    let long = RefCell::new(String::new());
    let mut sink = |part: crate::types::Part<'_>| long.borrow_mut().push_str(part.text);
    let mut rest = Cells::default();
    let place = TextPlace::Row { row: 0 };
    let mut out = Text::new(guard, &limits.file, &mut sink);
    add_cell(value, kind, format, book, &place, 0, &mut rest, &mut out)?;
    let long = long.into_inner();
    Ok(if long.is_empty() { rest.text } else { long })
}

/// The tables that a person defined on this sheet, with their names.
fn defined_tables<R: Read + Seek>(
    package: &mut Package<'_, R>,
    sheet: &str,
) -> Result<Vec<(String, Range)>> {
    let relations = package.relations(sheet)?;
    let tables = relations
        .into_values()
        .filter(|relation| relation.kind == "table");
    let mut paths: Vec<_> = tables.map(|relation| relation.path).collect();
    paths.sort();
    paths.dedup();
    let mut found = Vec::new();
    for path in paths {
        let Some(mut xml) = package.small_xml(&path)? else {
            continue;
        };
        loop {
            match xml.next()? {
                Node::Open(tag) => {
                    let name = tag.get("displayName").or_else(|| tag.get("name"));
                    let range = tag.get("ref").and_then(|range| Range::parse(&range));
                    if let ("table", Some(name), Some(range)) = (tag.name(), name, range) {
                        found.push((short(&name), range));
                    }
                    break;
                }
                Node::End => break,
                _ => {}
            }
        }
    }
    found.sort_by_key(|(_, range)| range.first);
    Ok(found)
}

impl Sheet {
    fn used(&self) -> Option<Range> {
        let first_row = self.cells.keys().next()?.0;
        let last_row = self.cells.keys().next_back()?.0;
        let first_column = self.cells.keys().map(|cell| cell.1).min()?;
        let last_column = self.cells.keys().map(|cell| cell.1).max()?;
        Some(Range {
            first: (first_row, first_column),
            last: (last_row, last_column),
        })
    }

    fn hand_over(&self, sheet: &str, defined: &[(String, Range)], out: &mut Out<'_>) -> Result<()> {
        let Some(used) = self.used() else {
            return Ok(());
        };
        // The same cells twice would only be confusing.
        if !matches!(defined, [(_, range)] if *range == used) {
            self.table(sheet, None, used, out)?;
        }
        for (name, range) in defined {
            // The part with something in it: a range can claim a million rows.
            let last = (range.last.0.min(used.last.0), range.last.1);
            if last.0 >= range.first.0 {
                self.table(sheet, Some(name.clone()), Range { last, ..*range }, out)?;
            }
        }
        Ok(())
    }

    fn table(
        &self,
        sheet: &str,
        name: Option<String>,
        range: Range,
        out: &mut Out<'_>,
    ) -> Result<()> {
        let height = (range.last.0 - range.first.0 + 1) as usize;
        let width = (range.last.1 - range.first.1 + 1) as usize;
        // Before memory is taken for them. `Out` cannot know about rows that were never made.
        let fits = height.min(out.cells_left() / width);
        let mut rows = vec![Vec::new(); fits];
        let end = range.first.0 + fits as u32;
        for (&(row, column), text) in self.cells.range((range.first.0, 0)..(end, 0)) {
            if (range.first.1..=range.last.1).contains(&column) {
                let cells: &mut Vec<String> = &mut rows[(row - range.first.0) as usize];
                cells.resize((column - range.first.1) as usize, String::new());
                cells.push(text.clone());
            }
        }
        let inside = |(row, column): (u32, u32)| {
            (range.first.0..=range.last.0).contains(&row)
                && (range.first.1..=range.last.1).contains(&column)
        };
        out.table(Table {
            place: Place::Sheet {
                sheet: sheet.to_owned(),
                range: range.to_string(),
                name,
            },
            columns: 0,
            rows,
            merged: self
                .merged
                .iter()
                .any(|merged| inside(merged.first) || inside(merged.last)),
            nested: false,
            uncalculated: self
                .uncalculated
                .iter()
                .filter(|&&cell| inside(cell))
                .count() as u64,
            truncated: self.truncated || fits < height,
            doubt: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_names() {
        for (name, cell) in [
            ("A1", (1, 1)),
            ("Z9", (9, 26)),
            ("AA10", (10, 27)),
            ("XFD1048576", (1_048_576, 16_384)),
        ] {
            assert_eq!(position(name), Some(cell));
            let range = Range {
                first: cell,
                last: cell,
            };
            assert_eq!(range.to_string(), name);
        }
        for name in ["", "A", "7", "A0", "XFE1", "A1048577", "AAAA1", "A-1", "é1"] {
            assert_eq!(position(name), None, "{name}");
        }
        assert_eq!(Range::parse("C3:B4"), None);
    }
}
