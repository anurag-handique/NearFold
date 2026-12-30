use std::fmt;
use std::time::Duration;

/// How much one file may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Checked while reading, so a single slow read can run slightly over.
    pub time: Duration,
    /// Text, Markdown, CSV and code files larger than this are refused: they are held in memory.
    pub text_file_bytes: u64,
    /// Office files larger than this are refused.
    pub office_file_bytes: u64,
    /// The most an Office file may unpack to, counted while unpacking rather than believed.
    pub unpacked_bytes: u64,
    /// Text handed over per file. The rest is left out and the summary says so.
    pub output_bytes: usize,
    /// Items in a ZIP file to list.
    pub zip_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(60),
            text_file_bytes: 32 << 20,
            office_file_bytes: 1 << 30,
            unpacked_bytes: 1 << 30,
            output_bytes: 64 << 20,
            zip_entries: 100_000,
        }
    }
}

/// Why a file was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    TooLarge,
    TooManyEntries,
    /// Unpacks to far more than its size suggests, like a "zip bomb".
    SuspiciousCompression,
    /// Built in a way that ordinary programs do not produce, such as overlapping items.
    Hostile,
    Damaged,
    PasswordProtected,
    /// The content does not match the type its name suggests.
    WrongType,
    /// A real format, but one that is not supported, such as the Office formats before 1997.
    Unsupported,
    /// Named like a text file, but it does not hold text.
    NotText,
    TimedOut,
    Cancelled,
    /// The system reported an error while reading.
    Unreadable,
    /// A mistake in Nearfold.
    Internal,
}

impl Reason {
    /// A fixed code, in the style of the scan reasons in docs/CONTRACTS.md. Never holds file content.
    pub fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::TooManyEntries => "too_many_entries",
            Self::SuspiciousCompression => "suspicious_compression",
            Self::Hostile => "hostile",
            Self::Damaged => "damaged",
            Self::PasswordProtected => "password_protected",
            Self::WrongType => "wrong_type",
            Self::Unsupported => "unsupported",
            Self::NotText => "not_text",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
            Self::Unreadable => "unreadable",
            Self::Internal => "internal",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Reason {}

/// A piece of text and where it is in the file.
#[derive(Debug, Clone, Copy)]
pub struct Part<'a> {
    pub place: &'a Place,
    pub text: &'a str,
}

/// Where a piece of text is. All numbers start at 1. `Display` gives the wording for a result.
///
/// Names come from the file: show them as plain text. Very long ones are cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Text and code. Line breaks are kept as `\n`, so a match can be traced to its exact line.
    Lines { first: u64, last: u64 },
    /// Markdown, under the nearest heading above. `None` before the first one.
    Heading {
        heading: Option<String>,
        first: u64,
        last: u64,
    },
    /// One row of a CSV file, counted as a spreadsheet would count it.
    Row { row: u64 },
    /// Word, under the nearest heading above. `None` before the first one.
    Section {
        heading: Option<String>,
        /// The paragraph in which this piece starts.
        paragraph: u64,
    },
    /// Word text that is outside the main text.
    Note(NoteKind),
    /// One row of an Excel sheet.
    SheetRow { sheet: String, row: u64 },
    /// `number` is the position in the slide show.
    Slide {
        number: u64,
        title: Option<String>,
        /// Speaker notes rather than the slide itself.
        notes: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Header,
    Footer,
    Footnote,
    Endnote,
    Comment,
    /// Text in a box, in files from before 2007. Newer files give it with the paragraph around it.
    TextBox,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn lines(f: &mut fmt::Formatter<'_>, first: u64, last: u64) -> fmt::Result {
            if first == last {
                write!(f, "Line {first}")
            } else {
                write!(f, "Lines {first} to {last}")
            }
        }
        match self {
            Self::Lines { first, last } => lines(f, *first, *last),
            Self::Heading {
                heading: Some(heading),
                ..
            }
            | Self::Section {
                heading: Some(heading),
                ..
            } => write!(f, "Section \"{heading}\""),
            Self::Heading { first, last, .. } => lines(f, *first, *last),
            Self::Section { paragraph, .. } => write!(f, "Paragraph {paragraph}"),
            Self::Row { row } => write!(f, "Row {row}"),
            Self::Note(NoteKind::TextBox) => f.write_str("Text box"),
            Self::Note(kind) => write!(f, "{kind:?}"),
            Self::SheetRow { sheet, row } => write!(f, "Sheet \"{sheet}\", row {row}"),
            Self::Slide { number, notes, .. } => {
                write!(f, "Slide {number}{}", if *notes { ", notes" } else { "" })
            }
        }
    }
}

/// What happened to a file that was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Pieces handed over.
    pub parts: u64,
    /// The text limit was reached, so the end of the file is missing.
    pub truncated: bool,
    /// Damaged slides, sheets or notes that were left out, so the text is incomplete.
    pub skipped: u64,
    /// The encoding of a text file. `None` for Office files.
    pub encoding: Option<&'static str>,
    /// The file did not say its encoding and it is not Unicode, so `encoding` is a guess and some
    /// letters may be wrong.
    pub encoding_guessed: bool,
    /// Some bytes had no meaning and were replaced by U+FFFD.
    pub replaced: bool,
}
