//! Finds the tables on a page, and says when what was found should not be trusted.

use crate::{Doubt, FoundTable};
use pdf_oxide::document::PdfDocument;
use pdf_oxide::elements::PathContent;
use pdf_oxide::geometry::Rect;
use pdf_oxide::structure::Table;

const TREE: &[u8] = b"/StructTreeRoot";

/// Hides the author's own marks for tables. The engine prefers them, but then blank cells go missing and the
/// next ones move to the left, and a table over several pages is given again on each of them. Files that keep
/// these marks compressed are not changed, and [`on_page`] looks closer at those.
pub fn without_marks(bytes: &mut [u8]) {
    let mut at = 0;
    while let Some(found) = bytes[at..]
        .windows(TREE.len())
        .position(|part| part == TREE)
    {
        at += found + TREE.len();
        bytes[at - 1] = b'_';
    }
}

/// The tables of one page from top to bottom, with at most `limit` bytes. Also says whether that left any out.
pub fn on_page(
    document: &PdfDocument,
    index: usize,
    limit: usize,
) -> Option<(Vec<FoundTable>, bool)> {
    let tables = document.extract_tables(index).ok()?;
    if tables.is_empty() {
        return Some((Vec::new(), false));
    }
    let paths = document.extract_paths(index).ok()?;
    let spans = document.extract_visible_spans(index).ok()?;
    let mut left = limit;
    let mut found = Vec::new();
    for table in tables {
        let (rows, merged, even) = rows(&table);
        let size: usize = rows.iter().flatten().map(|cell| cell.len() + 1).sum();
        if size > left {
            return Some((found, true));
        }
        left -= size;
        let written = |text: &str| {
            text.chars()
                .filter(|letter| !letter.is_whitespace())
                .count()
        };
        let in_cells: usize = rows.iter().flatten().map(|cell| written(cell)).sum();
        let doubt = if rows.iter().flatten().any(|cell| cell.contains('\u{fffd}')) {
            Some(Doubt::Letters)
        } else {
            let beside = table.bbox.as_ref().map_or(0, |area| {
                let inside = |span: &&pdf_oxide::layout::TextSpan| {
                    let middle = |start: f32, size: f32| start + size / 2.0;
                    let (x, y) = (
                        middle(span.bbox.x, span.bbox.width),
                        middle(span.bbox.y, span.bbox.height),
                    );
                    x > area.x && x < area.x + area.width && y > area.y && y < area.y + area.height
                };
                spans
                    .iter()
                    .filter(inside)
                    .map(|span| written(&span.text))
                    .sum()
            });
            if !even || table.tagged.is_some() || beside > in_cells {
                Some(Doubt::Uneven)
            } else if !has_column_lines(&paths, table.bbox.as_ref()) {
                Some(Doubt::Gaps)
            } else {
                None
            }
        };
        found.push(FoundTable {
            rows,
            merged,
            doubt,
        });
    }
    Some((found, false))
}

/// Every row as wide as the table: a merged cell gives its text once and is blank after that. Also whether any
/// was merged, and whether the cells filled the table exactly.
fn rows(table: &Table) -> (Vec<Vec<String>>, bool, bool) {
    // Cells that reach down from a row above: how many more rows each column is taken for.
    let mut taken: Vec<u32> = Vec::new();
    let (mut merged, mut even) = (false, true);
    let mut rows = Vec::new();
    for row in &table.rows {
        let mut cells: Vec<String> = Vec::new();
        let skip = |cells: &mut Vec<String>, taken: &mut Vec<u32>| {
            while let Some(rest) = taken.get_mut(cells.len()).filter(|rest| **rest > 0) {
                *rest -= 1;
                cells.push(String::new());
            }
        };
        for cell in &row.cells {
            skip(&mut cells, &mut taken);
            let text = clean(&cell.text);
            merged |= cell.colspan > 1 || cell.rowspan > 1;
            let wide = (cell.colspan.max(1) as usize).min(MOST);
            for at in 0..wide {
                let column = cells.len();
                if taken.len() <= column {
                    taken.resize(column + 1, 0);
                }
                taken[column] = cell.rowspan.saturating_sub(1);
                cells.push(if at == 0 { text.clone() } else { String::new() });
            }
            if cells.len() > MOST {
                even = false;
                break;
            }
        }
        skip(&mut cells, &mut taken);
        rows.push(cells);
    }
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    even &= rows.iter().all(|row| row.len() == width);
    (rows, merged, even)
}

/// More columns than fit on any page.
const MOST: usize = 1000;

/// Lines of a wrapped cell are one text.
fn clean(text: &str) -> String {
    text.split_whitespace()
        .map(|word| word.replace(char::is_control, ""))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether something drawn stands between columns: an upright line, or a box that is a cell.
fn has_column_lines(paths: &[PathContent], area: Option<&Rect>) -> bool {
    let Some(area) = area else { return false };
    paths.iter().any(|path| {
        let (x, y) = (path.bbox.x, path.bbox.y);
        let (wide, high) = (path.bbox.width.abs(), path.bbox.height.abs());
        let inside = x + wide > area.x + 2.0
            && x < area.x + area.width - 2.0
            && y < area.y + area.height
            && y + high > area.y;
        inside && high > 6.0 && wide < area.width * 0.95
    })
}
