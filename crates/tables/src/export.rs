//! Writes a table as CSV.

use crate::table::{Doubt, Table};
use std::io::{self, Write};

/// What was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export {
    /// Cells that got a `'` in front, because a spreadsheet would have run them as a formula. Tell the
    /// person when this is not zero.
    pub guarded: u64,
}

impl Table {
    /// Writes the table as CSV: UTF-8 with a mark, so that Excel shows every script correctly, commas,
    /// and Windows line breaks. The last row, after a blank one, says where the table is from; `file` is
    /// the name to give there. It comes last so that the first row stays the first row of the table.
    ///
    /// This writes to `out` only. The caller creates the file, where the person chose, and must not
    /// overwrite one.
    pub fn write_csv(&self, file: &str, out: &mut dyn Write) -> io::Result<Export> {
        let mut guarded = 0;
        out.write_all("\u{feff}".as_bytes())?;
        for row in &self.rows {
            for column in 0..self.columns {
                if column > 0 {
                    out.write_all(b",")?;
                }
                let cell = row.get(column).map_or("", String::as_str);
                guarded += u64::from(write_cell(cell, out)?);
            }
            // A row of one blank cell would be an empty line, which many programs leave out.
            if self.columns == 1 && row.first().is_none_or(String::is_empty) {
                out.write_all(b"\"\"")?;
            }
            out.write_all(b"\r\n")?;
        }
        out.write_all(b"\r\nSource,")?;
        write_cell(file, out)?;
        out.write_all(b",")?;
        write_cell(&self.place.to_string(), out)?;
        if self.truncated {
            out.write_all(b",The end of this table is missing")?;
        }
        out.write_all(match self.doubt {
            None => b"",
            Some(Doubt::Gaps) => {
                b",The columns were worked out from gaps in the text: compare with the source"
            }
            Some(Doubt::Uneven) => {
                b",Parts of this table may be wrong or missing: compare with the source"
            }
            Some(Doubt::Letters) => b",Some letters could not be read: compare with the source",
        })?;
        out.write_all(b"\r\n")?;
        Ok(Export { guarded })
    }
}

fn write_cell(cell: &str, out: &mut dyn Write) -> io::Result<bool> {
    let guard = is_formula(cell);
    let quote = cell.contains([',', '"', '\n', '\r', ';', '\t']) || cell.trim() != cell;
    if quote {
        out.write_all(b"\"")?;
    }
    if guard {
        out.write_all(b"'")?;
    }
    if quote {
        out.write_all(cell.replace('"', "\"\"").as_bytes())?;
        out.write_all(b"\"")?;
    } else {
        out.write_all(cell.as_bytes())?;
    }
    Ok(guard)
}

/// Whether a spreadsheet would run this text. A formula from an untrusted document can start a program
/// or send data away. Plain numbers such as `-4.9%` are safe and stay as they are.
fn is_formula(cell: &str) -> bool {
    let cell = cell.trim_start();
    match cell.chars().next() {
        // The wide forms count as well in East Asian versions.
        Some('=' | '@' | '＝' | '＠') => true,
        Some('+' | '-' | '＋' | '－') => !cell
            .chars()
            .skip(1)
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '%' | ' ')),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_told_from_numbers() {
        for cell in [
            "=1+1",
            "=cmd|' /C calc'!A0",
            "@SUM(A1)",
            "+1+cmd|' /C calc'!A0",
            "-2+3",
            " =1",
            "\t=1",
            "＝1",
        ] {
            assert!(is_formula(cell), "{cell}");
        }
        for cell in [
            "",
            "-",
            "-4.9%",
            "+8.7%",
            "-1,20,000",
            "+91 98765 43210",
            "a=b",
            "1-2",
        ] {
            assert!(!is_formula(cell), "{cell}");
        }
    }
}
