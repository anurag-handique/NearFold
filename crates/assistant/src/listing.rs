//! Requests that the index answers by itself, without a model: files by type, size, date and folder, how many there
//! are, copies, empty folders, words inside documents, and documents about something.
//!
//! Every word has to be understood. A filter that is not known is never left out: such a request is not read here.

use crate::wants::tidy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    Files(Filters),
    /// How many there are, and how much space they use. Counted by the index, never by a model.
    Count(Filters),
    Copies,
    EmptyFolders,
    /// What day it is.
    Date,
    /// What time it is.
    Time,
    /// Documents that have these words in their text. With quotation marks, in this order.
    Text {
        words: String,
        kinds: Vec<Kind>,
    },
    /// Documents that come close to this in what they mean.
    About {
        subject: String,
        kinds: Vec<Kind>,
    },
}

/// What a file must fulfil. All of it holds together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    /// Words of the name, such as "invoice".
    pub names: Vec<String>,
    /// Any of these types, or every type if there is none.
    pub kinds: Vec<Kind>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub when: Option<When>,
    /// The name of a folder, as the person wrote it.
    pub folder: Option<String>,
    pub order: Option<Order>,
}

/// When a file was last changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// The past days. 1 is today alone.
    Days(u32),
    Yesterday,
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
    /// The first and the last year.
    Years(Option<i32>, Option<i32>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Newest,
    Oldest,
    Largest,
    Smallest,
}

/// A type of files, as people call it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    pub one: &'static str,
    pub many: &'static str,
    /// Lower case, without the dot.
    pub extensions: &'static [&'static str],
}

const fn kind(one: &'static str, many: &'static str, extensions: &'static [&'static str]) -> Kind {
    Kind {
        one,
        many,
        extensions,
    }
}

const DOCUMENT: Kind = kind(
    "document",
    "documents",
    &[
        "pdf", "docx", "doc", "docm", "odt", "rtf", "txt", "md", "xlsx", "xls", "ods", "csv",
        "pptx", "ppt", "odp",
    ],
);
const IMAGE: Kind = kind(
    "picture",
    "pictures",
    &[
        "jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "svg", "avif",
    ],
);
const WORD: Kind = kind(
    "Word document",
    "Word documents",
    &["docx", "doc", "docm", "dotx", "odt", "rtf"],
);
const SHEET: Kind = kind(
    "spreadsheet",
    "spreadsheets",
    &["xlsx", "xls", "xlsm", "xlsb", "ods", "csv", "tsv"],
);
const SLIDES: Kind = kind(
    "presentation",
    "presentations",
    &["pptx", "ppt", "pptm", "ppsx", "odp"],
);
const AUDIO: Kind = kind(
    "sound file",
    "sound files",
    &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"],
);
const VIDEO: Kind = kind(
    "video",
    "videos",
    &[
        "mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg",
    ],
);
const ARCHIVE: Kind = kind(
    "archive",
    "archives",
    &["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
);

const KINDS: &[(&[&str], Kind)] = &[
    (&["document"], DOCUMENT),
    (&["photo", "picture", "image", "pic"], IMAGE),
    (&["word"], WORD),
    (&["spreadsheet", "excel"], SHEET),
    (&["presentation", "powerpoint", "slide"], SLIDES),
    (&["music", "song", "audio"], AUDIO),
    (&["video", "movie"], VIDEO),
    (&["archive"], ARCHIVE),
    (&["pdf"], kind("PDF file", "PDF files", &["pdf"])),
    (&["zip"], kind("ZIP file", "ZIP files", &["zip"])),
    (&["txt"], kind("TXT file", "TXT files", &["txt"])),
    (
        &["md", "markdown"],
        kind("Markdown file", "Markdown files", &["md"]),
    ),
    (&["csv"], kind("CSV file", "CSV files", &["csv"])),
    (&["docx"], kind("DOCX file", "DOCX files", &["docx"])),
    (&["xlsx"], kind("XLSX file", "XLSX files", &["xlsx"])),
    (&["pptx"], kind("PPTX file", "PPTX files", &["pptx"])),
    (
        &["jpg", "jpeg"],
        kind("JPG picture", "JPG pictures", &["jpg", "jpeg"]),
    ),
    (&["png"], kind("PNG picture", "PNG pictures", &["png"])),
    (&["mp3"], kind("MP3 file", "MP3 files", &["mp3"])),
    (&["mp4"], kind("MP4 video", "MP4 videos", &["mp4"])),
    (&["json"], kind("JSON file", "JSON files", &["json"])),
    (&["xml"], kind("XML file", "XML files", &["xml"])),
    (&["exe"], kind("EXE file", "EXE files", &["exe"])),
];

/// What people call their papers. The word is looked for in names.
const PAPERS: &[&str] = &[
    "agreement",
    "bill",
    "certificate",
    "contract",
    "invoice",
    "lease",
    "letter",
    "payslip",
    "policy",
    "receipt",
    "report",
    "resume",
    "statement",
    "ticket",
];

/// They ask for a list.
const ASKS: &[&str] = &[
    "find", "show", "list", "see", "get", "search", "look", "which", "display", "give", "have",
    "there",
];
/// They change nothing about what is meant.
const PLAIN: &[&str] = &[
    "a", "an", "all", "any", "are", "can", "could", "do", "every", "exist", "for", "hey", "i",
    "is", "it", "know", "like", "me", "modified", "changed", "edited", "updated", "my", "neofile",
    "now", "of", "ok", "on", "our", "pc", "please", "saved", "size", "sized", "stored", "than",
    "that", "the", "them", "to", "up", "want", "was", "we", "were", "what", "whats", "what's",
    "where", "with", "would", "you",
];
/// A name of a folder ends before these.
const AFTER_FOLDER: &[&str] = &[
    "from",
    "since",
    "before",
    "after",
    "over",
    "above",
    "under",
    "below",
    "larger",
    "bigger",
    "greater",
    "smaller",
    "less",
    "more",
    "changed",
    "modified",
    "edited",
    "that",
    "which",
    "today",
    "yesterday",
    "last",
    "past",
    "this",
    "sorted",
    "and",
    "with",
    "at",
];
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// "In my files" means everywhere.
const EVERYWHERE: &[&str] = &[
    "file",
    "files",
    "folder",
    "folders",
    "pc",
    "computer",
    "laptop",
    "index",
    "library",
    "total",
    "here",
    "all",
    "everything",
];

fn one(word: &str) -> &str {
    word.strip_suffix('s').unwrap_or(word)
}

/// The type that a word names: "pdfs", ".docx", "photos".
fn kind_of(word: &str) -> Option<Kind> {
    let word = word.trim_start_matches('.');
    KINDS
        .iter()
        .find(|(names, _)| names.contains(&word) || names.contains(&one(word)))
        .map(|(_, kind)| *kind)
}

struct Word<'a> {
    said: &'a str,
    /// Lower case, without the signs around it.
    plain: String,
}

fn split(request: &str) -> Vec<Word<'_>> {
    request
        .split_whitespace()
        .map(|said| {
            let sign = |letter: char| "?!,;:\"'“”‘’()".contains(letter);
            let said = said.trim_matches(sign).trim_end_matches(['.', '…']);
            Word {
                said: said.trim_matches(sign),
                plain: said.trim_matches(sign).to_lowercase(),
            }
        })
        .filter(|word| !word.plain.is_empty())
        .collect()
}

/// "10mb", "10 MB" or "1.5 gb", and how many words it took.
fn amount(words: &[Word]) -> Option<(i64, usize)> {
    let first = words.first()?.plain.as_str();
    let end = first
        .find(|letter: char| !letter.is_ascii_digit() && letter != '.')
        .unwrap_or(first.len());
    let number: f64 = first[..end].parse().ok()?;
    let (unit, took) = match &first[end..] {
        "" => (words.get(1)?.plain.as_str(), 2),
        unit => (unit, 1),
    };
    let unit = match one(unit) {
        "byte" => 1_i64,
        "kb" | "kilobyte" => 1 << 10,
        "mb" | "megabyte" => 1 << 20,
        "gb" | "gigabyte" => 1 << 30,
        "tb" | "terabyte" => 1 << 40,
        _ => return None,
    };
    let bytes = number * unit as f64;
    (bytes < 9e15).then_some((bytes.round() as i64, took))
}

fn year(word: &str) -> Option<i32> {
    let year = (word.len() == 4).then(|| word.parse().ok()).flatten()?;
    (1980..=2100).contains(&year).then_some(year)
}

#[derive(Default)]
struct Read {
    filters: Filters,
    counts: bool,
    asks: bool,
    /// "Files", a type or a paper.
    things: bool,
    copies: bool,
    empty: bool,
    folders: bool,
}

/// Puts a filter in its place. Two of a kind contradict each other, so nothing is read then.
fn set<T>(place: &mut Option<T>, value: T) -> Option<()> {
    place.is_none().then(|| *place = Some(value))
}

/// The time at the beginning of these words, and how many words it took.
fn when(words: &[Word]) -> Option<(When, usize)> {
    let word = |at: usize| words.get(at).map_or("", |word| word.plain.as_str());
    let (first, second) = (word(0), word(1));
    Some(match (first, second) {
        ("today", _) => (When::Days(1), 1),
        ("yesterday", _) => (When::Yesterday, 1),
        ("this" | "last" | "past", "week") => (When::Days(7), 2),
        ("this", "month") => (When::ThisMonth, 2),
        ("last", "month") => (When::LastMonth, 2),
        ("past", "month") => (When::Days(30), 2),
        ("this", "year") => (When::ThisYear, 2),
        ("last", "year") => (When::LastYear, 2),
        ("past", "year") => (When::Days(365), 2),
        ("last" | "past", number) => {
            let number: u32 = number
                .parse()
                .ok()
                .filter(|number| (1..=3650).contains(number))?;
            let days = match one(word(2)) {
                "day" => 1,
                "week" => 7,
                "month" => 30,
                "year" => 365,
                _ => return None,
            };
            (When::Days(number * days), 3)
        }
        _ => return None,
    })
}

/// Reads every word, or gives `None`.
fn read(words: &[Word]) -> Option<Read> {
    let mut read = Read::default();
    let filters = &mut read.filters;
    let mut at = 0;
    while at < words.len() {
        let here = words[at].plain.as_str();
        let next = words.get(at + 1).map_or("", |word| word.plain.as_str());
        let rest = &words[at..];
        let more = [
            "over", "above", "larger", "bigger", "greater", "more", "heavier",
        ]
        .contains(&here);
        let less = ["under", "below", "smaller", "less"].contains(&here);
        let bound = here == "at" && ["least", "most"].contains(&next);
        if more || less || bound {
            let skip = if bound || next == "than" { 2 } else { 1 };
            let (bytes, took) = amount(rest.get(skip..)?)?;
            if more || next == "least" {
                // "Over 10 MB" leaves out a file of just that size.
                set(&mut filters.min_size, bytes + i64::from(more))?;
            } else {
                set(&mut filters.max_size, (bytes - i64::from(less)).max(0))?;
            }
            at += skip + took;
            continue;
        }
        if let Some((time, took)) = when(rest) {
            set(&mut filters.when, time)?;
            at += took;
            continue;
        }
        if [
            "from", "in", "of", "inside", "during", "since", "before", "after",
        ]
        .contains(&here)
        {
            let after = at + 1 + usize::from(["the", "my"].contains(&next));
            if let Some(year) = year(next) {
                let years = match here {
                    "since" => When::Years(Some(year), None),
                    "after" => When::Years(Some(year + 1), None),
                    "before" => When::Years(None, Some(year - 1)),
                    _ => When::Years(Some(year), Some(year)),
                };
                set(&mut filters.when, years)?;
                at += 2;
                continue;
            }
            if ["since", "before", "after"].contains(&here) {
                return None;
            }
            if when(&words[after.min(words.len())..]).is_some() {
                at = after;
                continue;
            }
            if here != "of" && here != "during" {
                let end = (after..words.len())
                    .find(|&end| AFTER_FOLDER.contains(&words[end].plain.as_str()))
                    .unwrap_or(words.len());
                let mut name = &words[after.min(end)..end];
                let is_folder =
                    |word: &Word| ["folder", "directory"].contains(&word.plain.as_str());
                if name
                    .iter()
                    .all(|word| EVERYWHERE.contains(&word.plain.as_str()))
                {
                    at = end.max(after);
                    continue;
                }
                while let Some((first, others)) = name.split_first()
                    && (is_folder(first) || ["named", "called"].contains(&first.plain.as_str()))
                {
                    name = others;
                }
                if let Some((last, others)) = name.split_last()
                    && is_folder(last)
                {
                    name = others;
                }
                let odd = name
                    .iter()
                    .any(|word| MONTHS.contains(&word.plain.as_str()) || word.plain == "format");
                if name.is_empty() || name.len() > 4 || odd {
                    return None;
                }
                let name: Vec<&str> = name.iter().map(|word| word.said).collect();
                set(&mut filters.folder, name.join(" "))?;
                at = end;
                continue;
            }
        }
        match (here, next) {
            ("how", "many") => {
                read.counts = true;
                at += 2;
                continue;
            }
            ("how", "much") if words.get(at + 2).is_some_and(|word| word.plain == "space") => {
                read.counts = true;
                at += 3;
                continue;
            }
            ("total", "size" | "number") => {
                read.counts = true;
                at += 2;
                continue;
            }
            ("number" | "count", _) => read.counts = true,
            ("take" | "use" | "does", _) if read.counts => {}
            ("duplicate" | "duplicates" | "duplicated" | "copies" | "identical", _) => {
                read.copies = true
            }
            ("empty", _) => read.empty = true,
            ("folder" | "folders" | "directories", _) => read.folders = true,
            ("large" | "largest" | "big" | "biggest" | "huge", _) => {
                set(&mut filters.order, Order::Largest)?
            }
            ("small" | "smallest" | "tiny", _) => set(&mut filters.order, Order::Smallest)?,
            ("old" | "oldest", _) => set(&mut filters.order, Order::Oldest)?,
            ("new" | "newest" | "latest" | "recent" | "recently", _) => {
                set(&mut filters.order, Order::Newest)?
            }
            ("file" | "files", _) => read.things = true,
            ("and" | "or", _) if kind_of(next).is_some() && !filters.kinds.is_empty() => {}
            _ if PAPERS.contains(&one(here)) => {
                // "Invoices and receipts" are not files with both words.
                if !filters.names.is_empty() {
                    return None;
                }
                filters.names.push(one(here).to_owned());
                read.things = true;
            }
            _ if ASKS.contains(&here) => read.asks = true,
            _ if PLAIN.contains(&here) => {}
            _ => {
                let kind = kind_of(here)?;
                read.things = true;
                // "PDF documents" are PDF files.
                if kind != DOCUMENT || filters.kinds.is_empty() {
                    filters.kinds.push(kind);
                }
            }
        }
        at += 1;
    }
    Some(read)
}

const HAS: &[&str] = &[
    "containing",
    "contains",
    "contain",
    "mentioning",
    "mentions",
    "mention",
    "saying",
];
const ABOUT: &[&str] = &["about", "regarding", "concerning"];

/// "Files containing X" and "files about X". The words before only ask for files.
fn inside(words: &[Word]) -> Option<Listing> {
    let at = words.iter().position(|word| {
        HAS.contains(&word.plain.as_str()) || ABOUT.contains(&word.plain.as_str())
    })?;
    let (before, mut rest) = (&words[..at], &words[at + 1..]);
    let anything = |word: &Word| ["anything", "something"].contains(&word.plain.as_str());
    let asked: Vec<Word> = before
        .iter()
        .filter(|word| !anything(word))
        .map(|word| Word {
            said: word.said,
            plain: word.plain.clone(),
        })
        .collect();
    let Read {
        filters,
        things,
        counts: false,
        copies: false,
        empty: false,
        folders: false,
        ..
    } = read(&asked)?
    else {
        return None;
    };
    let kinds = filters.kinds.clone();
    let only_kinds = Filters {
        kinds: filters.kinds.clone(),
        ..Filters::default()
    };
    if !(things || before.iter().any(anything)) || filters != only_kinds {
        return None;
    }
    // "In my files" at the end says nothing new.
    if let [first @ .., a, b, c] = rest
        && a.plain == "in"
        && b.plain == "my"
        && ["files", "documents"].contains(&c.plain.as_str())
    {
        rest = first;
    }
    let mut phrase = false;
    while let Some((first, others)) = rest.split_first()
        && !others.is_empty()
        && (["the", "a", "an"].contains(&first.plain.as_str())
            || ["word", "words", "phrase", "text", "term"].contains(&first.plain.as_str()))
    {
        phrase |= first.plain == "phrase";
        rest = others;
    }
    let text: Vec<&str> = rest.iter().map(|word| word.said).collect();
    let text = text.join(" ").replace('"', "");
    if !text.contains(char::is_alphanumeric) {
        return None;
    }
    if ABOUT.contains(&words[at].plain.as_str()) {
        return Some(Listing::About {
            subject: text,
            kinds,
        });
    }
    Some(Listing::Text {
        words: if phrase { format!("\"{text}\"") } else { text },
        kinds,
    })
}

/// "What time is it?" and "what is the date today?".
fn clock(words: &[Word]) -> Option<Listing> {
    let has = |wanted: &str| words.iter().any(|word| word.plain == wanted);
    let around = [
        "what", "what's", "whats", "is", "it", "the", "time", "date", "day", "today", "today's",
        "todays", "now", "right", "current", "tell", "me", "can", "could", "you", "please", "of",
        "week",
    ];
    let asks = has("what") || has("what's") || has("whats") || has("tell") || has("current");
    if !asks
        || !words
            .iter()
            .all(|word| around.contains(&word.plain.as_str()))
    {
        return None;
    }
    match (has("time"), has("date") || has("day")) {
        (true, false) => Some(Listing::Time),
        (false, true) => Some(Listing::Date),
        _ => None,
    }
}

/// Reads a request, typed or spoken. `None` if a word of it is not understood, or if it asks for an answer.
#[must_use]
pub fn listing(request: &str) -> Option<Listing> {
    let request = tidy(request);
    let words = split(&request);
    if let Some(clock) = clock(&words) {
        return Some(clock);
    }
    if let Some(found) = inside(&words) {
        // What stood in quotation marks belongs together.
        let quoted = request.matches(['"', '“', '”']).count() == 2;
        return Some(match found {
            Listing::Text { words, kinds } if quoted && !words.starts_with('"') => Listing::Text {
                words: format!("\"{words}\""),
                kinds,
            },
            other => other,
        });
    }
    let read = read(&words)?;
    let mut filters = read.filters;
    let plain = filters == Filters::default();
    if read.copies {
        return (plain && !read.folders).then_some(Listing::Copies);
    }
    if read.folders {
        return (plain && read.empty && !read.things).then_some(Listing::EmptyFolders);
    }
    if !read.things {
        return None;
    }
    if read.empty {
        set(&mut filters.max_size, 0)?;
    }
    if read.counts {
        return Some(Listing::Count(filters));
    }
    let strong = filters.min_size.is_some()
        || filters.max_size.is_some()
        || filters.when.is_some()
        || filters.order.is_some()
        || filters.folder.is_some();
    // "Find the lease" looks for a name, and "what is my lease?" asks for an answer.
    (strong || (read.asks && !filters.kinds.is_empty())).then_some(Listing::Files(filters))
}

/// What only the internet knows now. Neofile is offline, and says so instead of guessing from documents.
#[must_use]
pub fn is_live(request: &str) -> bool {
    let words = split(request);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.plain.as_str()));
    let pair = |first: &str, second: &str| {
        words
            .windows(2)
            .any(|two| two[0].plain == first && one(&two[1].plain) == second)
    };
    let own = has(&[
        "my",
        "file",
        "files",
        "document",
        "documents",
        "folder",
        "find",
        "pdf",
        "report",
        "named",
        "called",
        "move",
        "rename",
    ]);
    let now = has(&[
        "today",
        "now",
        "tonight",
        "tomorrow",
        "latest",
        "current",
        "currently",
        "live",
    ]);
    let asks = words.first().is_some_and(|word| {
        ["what", "what's", "whats", "how", "who", "is", "will"].contains(&word.plain.as_str())
    });
    let topic = has(&["weather", "news", "headlines"])
        || pair("stock", "price")
        || pair("share", "price")
        || pair("exchange", "rate")
        || pair("cricket", "score")
        || pair("football", "score")
        || pair("live", "score");
    topic && !own && (now || (asks && has(&["weather"])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(request: &str) -> Filters {
        match listing(request) {
            Some(Listing::Files(filters)) => filters,
            other => panic!("{request}: {other:?}"),
        }
    }

    #[test]
    fn types_sizes_dates_and_folders_are_read_together() {
        let read = files(
            "Show me all PDF files larger than 10 MB in Downloads changed in the last 7 days",
        );
        assert_eq!(read.kinds[0].extensions, ["pdf"]);
        assert_eq!(read.min_size, Some(10 * 1024 * 1024 + 1));
        assert_eq!(read.folder.as_deref(), Some("Downloads"));
        assert_eq!(read.when, Some(When::Days(7)));
        assert_eq!(
            files("find invoices from 2025").when,
            Some(When::Years(Some(2025), Some(2025)))
        );
        assert_eq!(files("find invoices from 2025").names, ["invoice"]);
        assert_eq!(files("photos from yesterday").when, Some(When::Yesterday));
        assert_eq!(
            files("files changed this month").when,
            Some(When::ThisMonth)
        );
        assert_eq!(files("videos at least 1.5gb").min_size, Some(3 * (1 << 29)));
        assert_eq!(
            files("zip files under 100kb").max_size,
            Some(100 * 1024 - 1)
        );
        assert_eq!(
            files("what are my largest files?").order,
            Some(Order::Largest)
        );
        assert_eq!(files("show word and excel files").kinds.len(), 2);
        assert_eq!(files("list .docx files").kinds[0].extensions, ["docx"]);
        assert_eq!(
            files("pdf documents in the folder named Home Bills")
                .folder
                .as_deref(),
            Some("Home Bills")
        );
        assert_eq!(
            files("list the PDFs in फ़ाइलें").folder.as_deref(),
            Some("फ़ाइलें")
        );
        assert_eq!(files("show my pdfs in my files").folder, None);
    }

    #[test]
    fn counts_copies_and_empty_folders() {
        assert!(
            matches!(listing("How many PDFs do I have?"), Some(Listing::Count(read)) if read.kinds.len() == 1)
        );
        assert!(matches!(
            listing("how much space do my videos take"),
            Some(Listing::Count(_))
        ));
        assert!(
            matches!(listing("how many files are in Downloads"), Some(Listing::Count(read)) if read.folder.is_some())
        );
        for request in [
            "find duplicate files",
            "Do I have any duplicates?",
            "show identical files",
        ] {
            assert_eq!(listing(request), Some(Listing::Copies), "{request}");
        }
        assert_eq!(
            listing("show me empty folders"),
            Some(Listing::EmptyFolders)
        );
        assert_eq!(files("show empty files").max_size, Some(0));
    }

    #[test]
    fn words_inside_and_subjects() {
        let text = |request: &str| match listing(request) {
            Some(Listing::Text { words, .. }) => words,
            other => panic!("{request}: {other:?}"),
        };
        assert_eq!(text("find files containing boiler repair"), "boiler repair");
        assert_eq!(
            text("which documents mention \"notice period\"?"),
            "\"notice period\""
        );
        assert_eq!(
            text("PDFs containing the phrase notice period"),
            "\"notice period\""
        );
        let about = |request: &str| match listing(request) {
            Some(Listing::About { subject, .. }) => subject,
            other => panic!("{request}: {other:?}"),
        };
        assert_eq!(about("find files about home insurance"), "home insurance");
        assert_eq!(
            about("do I have anything about solar panels?"),
            "solar panels"
        );
    }

    #[test]
    fn what_is_not_fully_understood_is_not_read() {
        for request in [
            "What is the rent in the lease?",
            "What is my invoice?",
            "How much is the latest invoice?",
            "Summarise my PDFs",
            "Compare the two contracts from 2024",
            "find invoices from 2024 from 2025",
            "find files from January 2025",
            "show PDFs larger than my thumb",
            "show PDFs created by Asha",
            "find the lease",
            "find a file named report.pdf",
            "Tell me about the lease",
            "What do my documents say about the deposit?",
            "Does my lease mention pets?",
            "Who signed the contract?",
            "find copies of the lease",
            "invoices and receipts from 2025",
            "",
        ] {
            assert_eq!(listing(request), None, "{request}");
        }
    }

    #[test]
    fn the_date_and_the_time() {
        for request in [
            "What time is it?",
            "what's the time now",
            "tell me the current time",
        ] {
            assert_eq!(listing(request), Some(Listing::Time), "{request}");
        }
        for request in [
            "What is today's date?",
            "what day is it today",
            "what is the date",
        ] {
            assert_eq!(listing(request), Some(Listing::Date), "{request}");
        }
        for request in [
            "What is the date of the invoice?",
            "what is the due date",
            "date",
            "what is today",
        ] {
            assert_eq!(listing(request), None, "{request}");
        }
    }

    #[test]
    fn live_questions_are_known() {
        for request in [
            "What's the weather in Delhi?",
            "latest news",
            "what is the stock price of Tesla today",
            "who won, what is the live score now",
        ] {
            assert!(is_live(request), "{request}");
        }
        for request in [
            "find the weather report",
            "latest newsletter",
            "What does my document say about the news today?",
            "What is the exchange rate in the contract?",
        ] {
            assert!(!is_live(request), "{request}");
        }
    }
}
