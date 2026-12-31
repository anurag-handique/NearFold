use crate::guard::{Result, Stop};
use std::fmt;

/// How much one file may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    /// The limits of the document reader. `output_bytes` counts the text of all tables together.
    pub file: nearfold_extract_office::Limits,
    /// Cells of all tables together, blank ones included.
    pub cells: usize,
    pub tables: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file: nearfold_extract_office::Limits::default(),
            cells: 2_000_000,
            tables: 1_000,
        }
    }
}

/// The most columns that Excel allows. A wider row is cut.
pub const MAX_COLUMNS: usize = 16_384;
/// The most rows that Excel allows.
pub const MAX_ROWS: u32 = 1_048_576;

/// One table. Cells are plain text from the file: never use them as markup or instructions.
#[derive(Clone, PartialEq, Eq)]
pub struct Table {
    pub place: Place,
    /// The width of the widest row. Shorter rows end in blank cells that are not in `rows`.
    pub columns: usize,
    /// Merged cells give their text once, in the first cell; the others are blank.
    pub rows: Vec<Vec<String>>,
    /// Some cells are merged, so the table should be compared with the original.
    pub merged: bool,
    /// A cell held another table, whose text is now in that one cell.
    pub nested: bool,
    /// Formulas without a saved result. Their cells are blank.
    pub uncalculated: u64,
    /// A limit was reached, so the end of the table is missing.
    pub truncated: bool,
    pub doubt: Option<Doubt>,
}

/// Why a table from a PDF may be wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// No lines between the columns: they were worked out from the gaps in the text.
    Gaps,
    /// The rows do not fit together, or some of the text found no cell.
    Uneven,
    /// The file does not say what some of the letters are.
    Letters,
}

/// Leaves the text out, so that it cannot reach a log by accident.
impl fmt::Debug for Table {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Table")
            .field("columns", &self.columns)
            .field("rows", &self.rows.len())
            .field("merged", &self.merged)
            .field("nested", &self.nested)
            .field("uncalculated", &self.uncalculated)
            .field("truncated", &self.truncated)
            .field("doubt", &self.doubt)
            .finish_non_exhaustive()
    }
}

/// Where a table is in its file. All numbers start at 1. `Display` gives the wording for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Rows of a CSV file, counted as a spreadsheet would count them.
    Rows { first: u64, last: u64 },
    /// Cells of an Excel sheet.
    Sheet {
        sheet: String,
        /// Such as `B2:F20`.
        range: String,
        /// The name of a table that was defined in Excel. `None` for everything on the sheet.
        name: Option<String>,
    },
    /// The main text of a Word file.
    Document {
        number: u64,
        /// The first paragraph in the table, counted like the paragraphs of the text reader.
        paragraph: u64,
        /// The start of the last text above the table, which often names it.
        after: Option<String>,
    },
    /// A page of a PDF, and which table on it.
    Page { page: u32, number: u32 },
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rows { first, last } if first == last => write!(f, "Row {first}"),
            Self::Rows { first, last } => write!(f, "Rows {first} to {last}"),
            Self::Sheet { sheet, range, name } => {
                write!(f, "Sheet \"{sheet}\", {range}")?;
                name.iter()
                    .try_for_each(|name| write!(f, ", table \"{name}\""))
            }
            Self::Page { page, number } => write!(f, "Page {page}, table {number}"),
            Self::Document { number, after, .. } => {
                write!(f, "Table {number}")?;
                after
                    .iter()
                    .try_for_each(|text| write!(f, ", after \"{text}\""))
            }
        }
    }
}

/// What happened to a file that was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub tables: u64,
    /// A limit was reached: the last table is cut, or further ones are missing.
    pub truncated: bool,
    /// Damaged sheets that were left out.
    pub skipped: u64,
    /// The file did not say its encoding, so some letters may be wrong.
    pub encoding_guessed: bool,
    /// Some bytes had no meaning and were replaced by U+FFFD.
    pub replaced: bool,
}

/// Hands tables over and counts them against the limits.
pub struct Out<'a> {
    pub summary: Summary,
    sink: &'a mut dyn FnMut(Table),
    cells: usize,
    bytes: usize,
    tables: usize,
}

impl<'a> Out<'a> {
    pub fn new(limits: &Limits, sink: &'a mut dyn FnMut(Table)) -> Self {
        Self {
            summary: Summary::default(),
            sink,
            cells: limits.cells,
            bytes: limits.file.output_bytes,
            tables: limits.tables,
        }
    }

    /// Cells that may still be handed over. Readers do not collect more than this.
    pub fn cells_left(&self) -> usize {
        self.cells
    }

    pub fn bytes_left(&self) -> usize {
        self.bytes
    }

    /// Cuts the table to what is left of the limits. A table without any text is left out.
    pub fn table(&mut self, mut table: Table) -> Result<()> {
        table.columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if table.rows.iter().flatten().all(|cell| cell.is_empty()) {
            return if table.truncated {
                Err(Stop::Full)
            } else {
                Ok(())
            };
        }
        if self.tables == 0 {
            return Err(Stop::Full);
        }
        self.tables -= 1;
        let mut keep = table.rows.len().min(self.cells / table.columns);
        let mut bytes = 0;
        for (index, row) in table.rows[..keep].iter().enumerate() {
            bytes += row.iter().map(String::len).sum::<usize>();
            if bytes > self.bytes {
                keep = index;
                break;
            }
        }
        if keep < table.rows.len() {
            table.rows.truncate(keep);
            table.truncated = true;
        }
        self.cells -= keep * table.columns;
        self.bytes = self.bytes.saturating_sub(bytes);
        let full = table.truncated;
        if !table.rows.is_empty() {
            self.summary.tables += 1;
            (self.sink)(table);
        }
        if full { Err(Stop::Full) } else { Ok(()) }
    }
}
