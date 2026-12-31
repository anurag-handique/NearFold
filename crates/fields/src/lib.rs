//! Finds dates, amounts of money and organisations in the text of a document (DOC-09).
//!
//! Fixed rules for English and Hindi, no AI model. [`find`] works only on the text it is given: this
//! crate opens no file, starts no program and has no network code. The text is untrusted. It is only
//! compared with fixed word lists, never followed, and `Debug` output and errors leave it out.
//!
//! Every value has a [`Span`]: the bytes of the given text it was read from. Where the text allows more
//! than one meaning, such as 03/04/2026, the value is [`Value::Unclear`] and lists the possible ones.
//!
//! The rules miss things. The README of this crate lists what is not found.

mod amounts;
mod dates;
mod decimal;
mod lexicon;
mod organisations;
mod tokens;

pub use decimal::Decimal;

use std::fmt;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

/// How much one text may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    pub time: Duration,
    /// Longer texts are refused. One line without an empty line after it can take ten times its size in
    /// memory; ordinary text takes far less.
    pub text_bytes: usize,
    /// Values of each kind. The rest is left out, and [`Fields::truncated`] says so.
    pub values: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(10),
            // As much text as Nearfold stores for one document.
            text_bytes: 8 << 20,
            values: 20_000,
        }
    }
}

/// Why a text was not read. The codes are the ones of `nearfold-protocol`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    TooLarge,
    TimedOut,
    Cancelled,
    /// A mistake in Nearfold.
    Internal,
}

impl Reason {
    /// A fixed code. Never holds document text.
    pub fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::TimedOut => "timed_out",
            Self::Cancelled => "cancelled",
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

/// A place in the given text, counted in bytes from its start. Always on letter boundaries, so
/// `&text[span.range()]` is the value as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }
}

/// What a text means, or everything it could mean.
#[derive(Clone, PartialEq, Eq)]
pub enum Value<T> {
    Clear(T),
    /// Always two or more different ones. The order says nothing about which is more likely. Show it as unclear and never pick one.
    Unclear(Vec<T>),
}

impl<T: PartialEq> Value<T> {
    /// The meaning, if there is only one.
    pub fn clear(&self) -> Option<&T> {
        match self {
            Self::Clear(value) => Some(value),
            Self::Unclear(_) => None,
        }
    }

    fn from_readings(all: Vec<T>) -> Option<Self> {
        let mut readings: Vec<T> = Vec::new();
        for reading in all {
            if !readings.contains(&reading) {
                readings.push(reading);
            }
        }
        match readings.len() {
            0 => None,
            1 => readings.pop().map(Self::Clear),
            _ => Some(Self::Unclear(readings)),
        }
    }
}

/// Leaves the value out.
impl<T> fmt::Debug for Value<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clear(_) => formatter.write_str("Clear"),
            Self::Unclear(readings) => write!(formatter, "Unclear({})", readings.len()),
        }
    }
}

/// A date of the ordinary (Gregorian) calendar, as completely as it is written. Only days that exist.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum When {
    Day {
        year: u16,
        month: u8,
        day: u8,
    },
    /// Written without a day.
    Month {
        year: u16,
        month: u8,
    },
    /// Written without a year.
    DayOfYear {
        month: u8,
        day: u8,
    },
}

/// `2026-04-03`, `2026-04` or `--04-03`, as in ISO 8601.
impl fmt::Display for When {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Day { year, month, day } => write!(formatter, "{year:04}-{month:02}-{day:02}"),
            Self::Month { year, month } => write!(formatter, "{year:04}-{month:02}"),
            Self::DayOfYear { month, day } => write!(formatter, "--{month:02}-{day:02}"),
        }
    }
}

/// Leaves the date out.
impl fmt::Debug for When {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Day { .. } => "Day",
            Self::Month { .. } => "Month",
            Self::DayOfYear { .. } => "DayOfYear",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Date {
    pub span: Span,
    pub value: Value<When>,
}

/// The sign or word that was written. Several countries share each of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Currency {
    Rupee,
    Dollar,
    Euro,
    Pound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Amount {
    pub span: Span,
    /// The full number: "2.5 lakh" is 250000. Below zero if a minus sign stands directly before it.
    pub value: Value<Decimal>,
    /// `None` for a number in lakh or crore without a currency. It may count something else than money.
    pub currency: Option<Currency>,
}

/// Why something was taken for an organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Basis {
    /// It ends with a legal form, such as "Pvt. Ltd." or "लिमिटेड".
    LegalForm,
    /// It has a word for a kind of organisation, such as "Bank" or "विश्वविद्यालय".
    KindWord,
    /// It stands after "M/s" or "मेसर्स", which mark a firm in India.
    FirmMark,
    /// It stands after a label, such as "Vendor:". This can be a person too.
    Label,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Organisation {
    /// The name. The text at this place is the value.
    pub span: Span,
    pub basis: Basis,
    /// False if this may be no organisation, or if the name may start or end elsewhere. Names in Hindi
    /// are mostly unsure, because Hindi has no capital letters that show where a name starts.
    pub sure: bool,
}

/// Each list is in the order of the text. Places in one list never overlap.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Fields {
    pub dates: Vec<Date>,
    pub amounts: Vec<Amount>,
    pub organisations: Vec<Organisation>,
    /// There were more than [`Limits`] allow.
    pub truncated: bool,
}

/// Only how many there are.
impl fmt::Debug for Fields {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Fields")
            .field("dates", &self.dates.len())
            .field("amounts", &self.amounts.len())
            .field("organisations", &self.organisations.len())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// Finds the dates, amounts and organisations in a text. `cancelled` is asked every few hundred words.
///
/// Give it whole passages: a value that is cut in two by the end of the text is missed or read short.
pub fn find(text: &str, limits: &Limits, cancelled: &dyn Fn() -> bool) -> Result<Fields, Reason> {
    if text.len() > limits.text_bytes || u32::try_from(text.len()).is_err() {
        return Err(Reason::TooLarge);
    }
    catch_unwind(AssertUnwindSafe(|| read(text, limits, cancelled)))
        .unwrap_or(Err(Reason::Internal))
}

fn read(text: &str, limits: &Limits, cancelled: &dyn Fn() -> bool) -> Result<Fields, Reason> {
    let mut watch = Watch::new(limits.time, cancelled);
    let mut fields = Fields::default();
    let mut reader = tokens::Reader::new(text);
    let mut block = Vec::new();
    // Nothing reaches across an empty line, so the text is read in blocks.
    while reader.next_block(&mut block, &mut watch)? {
        let tokens = tokens::Tokens::new(text, &block);
        let first = fields.dates.len();
        dates::find(tokens, &mut fields.dates, &mut watch)?;
        amounts::find(
            tokens,
            &fields.dates[first..],
            &mut fields.amounts,
            &mut watch,
        )?;
        organisations::find(tokens, &mut fields.organisations, &mut watch)?;
        let most = limits.values;
        if fields.dates.len() > most
            || fields.amounts.len() > most
            || fields.organisations.len() > most
        {
            fields.truncated = true;
            fields.dates.truncate(most);
            fields.amounts.truncate(most);
            fields.organisations.truncate(most);
            // The kinds that are not full yet would need the rest of the text, but a text with this
            // many values is not a document that a person reads.
            break;
        }
    }
    Ok(fields)
}

/// Stops the work when it takes too long or is cancelled.
struct Watch<'a> {
    end: Option<Instant>,
    cancelled: &'a dyn Fn() -> bool,
    steps: u32,
}

impl<'a> Watch<'a> {
    fn new(time: Duration, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            end: Instant::now().checked_add(time),
            cancelled,
            steps: 0,
        }
    }

    fn step(&mut self) -> Result<(), Reason> {
        if self.steps.is_multiple_of(512) {
            if (self.cancelled)() {
                return Err(Reason::Cancelled);
            }
            if self.end.is_some_and(|end| Instant::now() >= end) {
                return Err(Reason::TimedOut);
            }
        }
        self.steps = self.steps.wrapping_add(1);
        Ok(())
    }
}
