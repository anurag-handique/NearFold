//! What can be asked about a document, and what comes back.

use base64::{Engine, prelude::BASE64_STANDARD as STANDARD};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Which reader to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Markdown,
    Csv,
    /// Source code and configuration. Read as text and never run.
    Code,
    Word,
    Excel,
    PowerPoint,
    Pdf,
    /// A photo or another picture. Its text is read with [`Ocr`], as if it were a PDF of one page.
    Picture,
    /// Sound or video. Only its description is read; nothing is decoded or played.
    Media,
    /// Lists what is inside. Nothing is unpacked.
    Zip,
    /// The same. These are never unpacked at all.
    Rar,
}

/// What to do with the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// Its text, or for a ZIP or RAR the list of what is inside.
    Read(Kind),
    /// The tables of a Word, Excel, CSV or PDF file.
    Tables(Kind),
    /// The text of the documents inside a ZIP. Archives inside it stay closed, and scanned pages of
    /// PDFs in it are not read.
    ZipDocuments,
    /// The bytes of chosen items of a ZIP, given by their position in its list, from 0.
    ZipItems { numbers: Vec<usize>, bytes: u64 },
}

impl From<Kind> for Task {
    fn from(kind: Kind) -> Self {
        Self::Read(kind)
    }
}

/// How much one document may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// For the worker itself, which reads everything except PDFs.
    pub memory_bytes: usize,
    /// For one document other than a PDF.
    pub time: Duration,
    /// Text handed over per document, PDFs included. The rest is left out and the summary says so.
    pub output_bytes: usize,
    pub text_file_bytes: u64,
    pub office_file_bytes: u64,
    /// The most an Office file may unpack to.
    pub unpacked_bytes: u64,
    /// Items in a ZIP file.
    pub zip_entries: usize,
    /// For the text of all documents in a ZIP together.
    pub zip_time: Duration,
    /// For the chosen items of a ZIP together.
    pub unpack_time: Duration,
    /// Cells of all tables of one document together, blank ones included.
    pub cells: usize,
    pub tables: usize,
    pub pdf: PdfLimits,
}

/// PDFs are read by a program of their own, started by the worker, with limits for each page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfLimits {
    pub file_bytes: u64,
    /// Later pages are left out and the summary says so.
    pub pages: u32,
    pub page_text_bytes: usize,
    pub memory_bytes: usize,
    /// For Tesseract, which is one more program.
    pub ocr_memory_bytes: u64,
    /// For opening the file, and again for each page, OCR included.
    pub page_time: Duration,
    /// For Tesseract on one page. Must be shorter than `page_time`.
    pub ocr_time: Duration,
    pub total_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            memory_bytes: 1 << 30,
            time: Duration::from_secs(60),
            output_bytes: 64 << 20,
            text_file_bytes: 32 << 20,
            office_file_bytes: 1 << 30,
            unpacked_bytes: 1 << 30,
            zip_entries: 100_000,
            zip_time: Duration::from_secs(5 * 60),
            unpack_time: Duration::from_secs(60 * 60),
            cells: 2_000_000,
            tables: 1_000,
            pdf: PdfLimits::default(),
        }
    }
}

impl Default for PdfLimits {
    fn default() -> Self {
        Self {
            file_bytes: 512 << 20,
            pages: 20_000,
            page_text_bytes: 4 << 20,
            memory_bytes: 1536 << 20,
            ocr_memory_bytes: 1 << 30,
            page_time: Duration::from_secs(60),
            ocr_time: Duration::from_secs(40),
            total_time: Duration::from_secs(60 * 60),
        }
    }
}

/// Where Tesseract is. Every path must be absolute: nothing is ever searched for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ocr {
    /// Must be in the folder of the worker program or below it.
    pub program: PathBuf,
    /// The folder with the `.traineddata` files.
    pub data: PathBuf,
    /// A private folder of the app for temporary files, which are deleted after each document.
    pub temporary: PathBuf,
    /// Language codes such as `eng` and `hin`, most likely first.
    pub languages: Vec<String>,
}

/// One piece of what was found, in document order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Text(Part),
    /// Only for [`Kind::Zip`].
    Entry(ZipEntry),
    /// Only for [`Kind::Media`], once.
    Media(Media),
    /// Only for [`Task::ZipDocuments`]: the full name of the document that the text after this is from.
    /// Never use it as a path.
    Inside(Name),
    /// Only for [`Task::Tables`]. Its rows follow.
    Table(Table),
    Rows(Rows),
    /// Only for [`Task::ZipItems`]: the next bytes of the item with this number.
    Bytes {
        number: usize,
        bytes: Bytes,
    },
    /// The item is complete, or what came of it is worthless.
    ItemEnd {
        number: usize,
        failure: Option<Failure>,
    },
}

/// A table without its cells. The numbers in `place` start at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub place: TablePlace,
    /// The width of the widest row. Shorter rows end in blank cells that are not sent.
    pub columns: usize,
    pub merged: bool,
    pub nested: bool,
    /// Formulas without a saved result.
    pub uncalculated: u64,
    pub truncated: bool,
    pub doubt: Option<TableDoubt>,
}

/// Why a table from a PDF may be wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableDoubt {
    Gaps,
    Uneven,
    Letters,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TablePlace {
    Rows {
        first: u64,
        last: u64,
    },
    Sheet {
        sheet: Name,
        /// Such as `B2:F20`.
        range: String,
        name: Option<Name>,
    },
    Document {
        number: u64,
        paragraph: u64,
        after: Option<Name>,
    },
    Page {
        page: u32,
        number: u32,
    },
}

/// Some rows of a table, as plain text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Rows(pub Vec<Vec<String>>);

impl Rows {
    /// Cells, and the bytes of their text.
    pub fn size(&self) -> (usize, usize) {
        let cells = self.0.iter().flatten();
        (cells.clone().count(), cells.map(String::len).sum())
    }
}

impl fmt::Debug for Rows {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "({} rows)", self.0.len())
    }
}

/// Part of a file, sent as Base64.
#[derive(Clone, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl fmt::Debug for Bytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "({} bytes)", self.0.len())
    }
}

impl Serialize for Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        // The error of the decoder would quote a letter of the file.
        let bytes = STANDARD.decode(text);
        bytes.map(Self).map_err(|_| de::Error::custom("not Base64"))
    }
}

/// A piece of text and where it is.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub place: Place,
    /// Empty only for a PDF page without text.
    pub text: String,
}

impl fmt::Debug for Part {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Part")
            .field("place", &self.place)
            .field("text_bytes", &self.text.len())
            .finish()
    }
}

/// A heading, title or name taken from the document. Show it as plain text.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Name(pub String);

impl fmt::Debug for Name {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "({} bytes)", self.0.len())
    }
}

/// Where a piece of text is. All numbers start at 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Text and code. Line breaks are kept as `\n`, so a match can be traced to its exact line.
    Lines { first: u64, last: u64 },
    /// Markdown, under the nearest heading above. `None` before the first one.
    Heading {
        heading: Option<Name>,
        first: u64,
        last: u64,
    },
    /// One row of a CSV file.
    Row { row: u64 },
    /// Word, under the nearest heading above. `None` before the first one.
    Section {
        heading: Option<Name>,
        paragraph: u64,
    },
    /// Word text that is outside the main text.
    Note(NoteKind),
    /// One row of an Excel sheet.
    SheetRow { sheet: Name, row: u64 },
    Slide {
        number: u64,
        title: Option<Name>,
        /// Speaker notes rather than the slide itself.
        notes: bool,
    },
    /// A PDF page, by its position in the file. A number printed on the page can differ. A picture is page 1.
    Page {
        number: u32,
        /// Set when the text was recognised from a picture: Tesseract's own estimate, from 0 to 100.
        confidence: Option<f32>,
        /// Set when text may be missing.
        problem: Option<PageProblem>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Header,
    Footer,
    Footnote,
    Endnote,
    Comment,
    TextBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageProblem {
    Unreadable,
    /// The page is a picture and [`Ocr`] was not given.
    NeedsOcr,
    OcrFailed,
    TimeLimit,
    /// The PDF reader stopped on this page: a crash, or more memory than allowed.
    Crashed,
    /// The page has more text than allowed; the rest was cut.
    TextLimit,
}

/// One item of a ZIP or RAR file, as the file describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipEntry {
    /// The full name with `/` between folders. Never use it as a path.
    pub name: Name,
    pub size: u64,
    pub packed: u64,
    /// Local time where the file was packed, of a zone nobody knows, unless `utc`.
    pub modified: Option<Modified>,
    pub utc: bool,
    pub folder: bool,
    pub encrypted: bool,
    /// Another archive. It is never opened.
    pub nested: bool,
    /// A link rather than a file.
    pub link: bool,
    /// The name tries to leave the folder it would be extracted to, or cannot be a file name.
    pub unsafe_name: bool,
}

/// What a sound or video file says about itself, and it may be wrong. `None` means that it does not say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    /// Such as "MP3".
    pub format: String,
    pub duration: Option<Duration>,
    /// The duration was calculated from the size of the file.
    pub duration_estimated: bool,
    pub video: Vec<Video>,
    pub audio: Vec<Audio>,
    pub title: Option<Name>,
    pub artist: Option<Name>,
    pub album: Option<Name>,
    pub album_artist: Option<Name>,
    pub date: Option<Name>,
    pub genre: Option<Name>,
    pub track: Option<Name>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    pub codec: Option<String>,
    /// Width and height in pixels, as shown.
    pub resolution: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audio {
    pub codec: Option<String>,
    pub channels: Option<u32>,
    pub sample_rate: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modified {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// What happened to a document that was read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// Items handed over.
    pub items: u64,
    /// A limit was reached, so the end of the document is missing.
    pub truncated: bool,
    /// Slides, sheets, notes or pages whose text is missing or incomplete.
    pub incomplete: u64,
    /// The encoding of a text file.
    pub encoding: Option<String>,
    /// `encoding` is a guess and some letters may be wrong.
    pub encoding_guessed: bool,
    /// Some bytes had no meaning and were replaced by U+FFFD.
    pub replaced: bool,
}

/// Why a document was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    TooLarge,
    TooManyEntries,
    /// Unpacks to far more than its size suggests, like a "zip bomb".
    SuspiciousCompression,
    /// Built in a way that ordinary programs do not produce.
    Hostile,
    Damaged,
    PasswordProtected,
    /// The content does not match the type its name suggests.
    WrongType,
    /// A real format, but one that is not supported.
    Unsupported,
    /// Named like a text file, but it does not hold text.
    NotText,
    TimedOut,
    Cancelled,
    /// The system reported an error while reading, or it is not an ordinary file.
    Unreadable,
    /// The reader stopped on this document: a crash, or more memory than allowed.
    Crashed,
    /// A mistake in Nearfold.
    Internal,
    /// The worker, or a program it needs, is missing or cannot run safely. This says nothing about
    /// the document.
    NotAvailable,
}

impl Failure {
    /// A fixed code for the index and the log. Never holds anything from a document.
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
            Self::Crashed => "crashed",
            Self::Internal => "internal",
            Self::NotAvailable => "not_available",
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Failure {}
