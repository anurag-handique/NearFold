//! Checks a set of documents against a list that the person made, such as the papers for a rental
//! application. These are checks to help, not legal or financial advice, and the results are worded so.

use crate::{Day, Document, Facts, Meaning, Source, Span, Value, words};

/// One entry of the list.
#[derive(Clone, PartialEq, Eq)]
pub struct Item {
    /// Words that name the document, such as "bank statement". Any one of them is enough.
    pub words: Vec<String>,
    /// How many different files are wanted. Zero counts as one.
    pub count: u16,
    /// The newest one should not be older than this.
    pub most_months: Option<u32>,
    /// Look for the day on which it ends, as in an identity card.
    pub must_be_valid: bool,
}

/// Leaves the words out.
impl std::fmt::Debug for Item {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Item({} files)", self.count)
    }
}

/// Where the words of an item are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    FileName,
    /// At the start of the document, where its title is.
    Start(Source),
    /// Only further on. The document may just name the other one, so it does not count as found.
    Mentioned(Source),
}

/// The day a document is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentDate {
    pub day: Day,
    /// `None`: no date was found in the text, so it is the day the file was changed.
    pub source: Option<Source>,
}

/// A document that fits an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    /// The place of the item in the list.
    pub item: usize,
    pub file: i64,
    pub basis: Basis,
    pub date: Option<DocumentDate>,
    /// The latest day found on which something in it ends.
    pub ends: Option<(Day, Source)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Files with fitting words are there. Whether they are the right ones is for the person to say.
    Present,
    /// No file was found. It may have another name.
    Missing,
    TooFew {
        found: usize,
        wanted: usize,
    },
    /// The newest one is this many whole months old.
    Old {
        months: u32,
    },
    /// The last day found on it has passed.
    Ended {
        on: Day,
    },
    /// The age or the last day could not be found.
    DateUnknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub item: usize,
    pub state: State,
    /// The newest first, those without a date last.
    pub found: Vec<Hit>,
    /// Files that only name it.
    pub mentioned: Vec<Hit>,
}

/// Bytes at the start of a document that are looked at for its title.
const START: usize = 300;

/// Compares one document with the list. `changed` is the day the file was changed. Documents can be loaded
/// one at a time: only the hits are needed for [`check`].
pub fn look(
    items: &[Item],
    name: &str,
    changed: Option<Day>,
    document: &Document<'_>,
    facts: &Facts,
    today: Day,
) -> Vec<Hit> {
    let name = words::list(name);
    let phrases: Vec<Vec<Vec<String>>> = items
        .iter()
        .map(|item| {
            item.words
                .iter()
                .map(|words| words::list(words))
                .filter(|words| !words.is_empty())
                .collect()
        })
        .collect();
    let mut bases: Vec<Option<Basis>> = phrases
        .iter()
        .map(|item| {
            item.iter()
                .any(|phrase| (0..name.len()).any(|at| starts_with(&name[at..], phrase)))
                .then_some(Basis::FileName)
        })
        .collect();

    let longest = phrases.iter().flatten().map(Vec::len).max().unwrap_or(0);
    let mut before = 0;
    for passage in document.passages {
        if longest == 0 || bases.iter().all(Option::is_some) {
            break;
        }
        // Only as many words as the longest phrase has are kept.
        let mut window: std::collections::VecDeque<(String, Span)> =
            std::collections::VecDeque::with_capacity(longest);
        let mut spans = words::spans(passage.text, words::whole(passage.text));
        loop {
            while window.len() < longest
                && let Some(span) = spans.next()
            {
                window.push_back((passage.text[span.range()].to_lowercase(), span));
            }
            let Some((_, first)) = window.front() else {
                break;
            };
            let start = first.start;
            for (basis, phrases) in bases.iter_mut().zip(&phrases) {
                if basis.is_some() {
                    continue;
                }
                let fits = phrases.iter().find(|phrase| {
                    window.len() >= phrase.len()
                        && window
                            .iter()
                            .zip(*phrase)
                            .all(|((word, _), wanted)| same(word, wanted))
                });
                if let Some(phrase) = fits {
                    let source = Source {
                        file: document.file,
                        passage: passage.id,
                        span: Span {
                            start,
                            end: window[phrase.len() - 1].1.end,
                        },
                    };
                    *basis = Some(if before + start < START {
                        Basis::Start(source)
                    } else {
                        Basis::Mentioned(source)
                    });
                }
            }
            window.pop_front();
        }
        before += passage.text.len();
    }

    let date = date(facts, today).or(changed.map(|day| DocumentDate { day, source: None }));
    let ends = clear_dates(facts)
        .filter(|(_, _, meaning, _)| *meaning == Some(Meaning::Ends))
        .map(|(_, last, _, source)| (last, source))
        .max();
    bases
        .into_iter()
        .enumerate()
        .filter_map(|(item, basis)| {
            Some(Hit {
                item,
                file: document.file,
                basis: basis?,
                date,
                ends,
            })
        })
        .collect()
}

fn starts_with(words: &[String], phrase: &[String]) -> bool {
    words.len() >= phrase.len()
        && words
            .iter()
            .zip(phrase)
            .all(|(word, wanted)| same(word, wanted))
}

/// "slips" is "slip".
fn same(word: &str, wanted: &str) -> bool {
    word == wanted
        || word.strip_suffix('s') == Some(wanted)
        || wanted.strip_suffix('s') == Some(word)
}

/// The first and last day that a date can be, for dates with one reading and a year.
fn clear_dates(facts: &Facts) -> impl Iterator<Item = (Day, Day, Option<Meaning>, Source)> + '_ {
    facts.dates.iter().filter_map(|found| {
        let Value::Clear(when) = &found.value else {
            return None;
        };
        let (first, last) = Day::range(*when)?;
        Some((first, last, found.meaning, found.source))
    })
}

/// The latest day in the text that is not after today and not a deadline or a birth.
fn date(facts: &Facts, today: Day) -> Option<DocumentDate> {
    clear_dates(facts)
        .filter(|(first, _, meaning, _)| {
            *first <= today
                && !meaning
                    .is_some_and(|meaning| meaning.is_deadline() || meaning == Meaning::Birth)
        })
        .map(|(_, last, _, source)| (last.min(today), source))
        .max_by_key(|(day, source)| (*day, std::cmp::Reverse(*source)))
        .map(|(day, source)| DocumentDate {
            day,
            source: Some(source),
        })
}

/// The result for each item, in the order of the list.
pub fn check(items: &[Item], hits: &[Hit], today: Day) -> Vec<Checked> {
    items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let (mut mentioned, mut found): (Vec<Hit>, Vec<Hit>) = hits
                .iter()
                .filter(|hit| hit.item == at)
                .partition(|hit| matches!(hit.basis, Basis::Mentioned(_)));
            for list in [&mut mentioned, &mut found] {
                list.sort_by_key(|hit| {
                    (std::cmp::Reverse(hit.date.map(|date| date.day)), hit.file)
                });
                list.dedup_by_key(|hit| hit.file);
            }
            Checked {
                item: at,
                state: state(item, &found, today),
                found,
                mentioned,
            }
        })
        .collect()
}

fn state(item: &Item, found: &[Hit], today: Day) -> State {
    let wanted = usize::from(item.count.max(1));
    if found.is_empty() {
        return State::Missing;
    }
    if found.len() < wanted {
        return State::TooFew {
            found: found.len(),
            wanted,
        };
    }
    if item.must_be_valid {
        match found.iter().filter_map(|hit| hit.ends).max() {
            None => return State::DateUnknown,
            Some((on, _)) if on < today => return State::Ended { on },
            Some(_) => {}
        }
    }
    if let Some(most) = item.most_months {
        match found.first().and_then(|hit| hit.date) {
            None => return State::DateUnknown,
            Some(date) => {
                let months = today.months_since(date.day);
                // Exactly that many months is still fine, a day more is not.
                let over = months > most || months == most && today.day() > date.day.day();
                if over {
                    return State::Old { months };
                }
            }
        }
    }
    State::Present
}
