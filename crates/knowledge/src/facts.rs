//! What one document says.

use crate::events::{self, Meaning};
use crate::{Document, Source, Span, names, topics, words};
use nearfold_fields::{self as fields, Reason, Value, When};
use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

/// How much one document may cost. The defaults are starting points, not measured optimums.
#[derive(Debug, Clone)]
pub struct Limits {
    pub time: Duration,
    /// Dates kept for one document. The rest is left out, and [`Facts::truncated`] says so.
    pub dates: usize,
    /// Different people and organisations kept for one document.
    pub names: usize,
    /// Places kept for each name. [`Named::count`] still counts them all.
    pub places: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(20),
            dates: 2_000,
            names: 2_000,
            places: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Organisation,
    Person,
    Topic,
}

/// Why something was taken for a name or topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum How {
    /// An organisation, found by the rules of `nearfold-fields`.
    Organisation(fields::Basis),
    /// It stands after a title, such as "Mr." or "श्री".
    Title,
    /// It stands after a label, such as "Tenant:".
    Label,
    /// The document repeats these words.
    Repeated,
}

/// A person, organisation or topic in one document.
#[derive(Clone, PartialEq, Eq)]
pub struct Named {
    pub kind: Kind,
    /// The same for different ways to write one name, such as "Pvt. Ltd." and "Private Limited".
    pub key: String,
    /// As it is written at the first place.
    pub name: String,
    pub how: How,
    /// False if this may be something else, or if the name may start or end elsewhere. Topics are never sure.
    pub sure: bool,
    /// How often it is in the document.
    pub count: u32,
    /// The first places, one at least.
    pub sources: Vec<Source>,
}

/// Leaves the name out.
impl fmt::Debug for Named {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Named({:?}, {} times)", self.kind, self.count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundDate {
    pub source: Source,
    /// The sentence or line around it, in the same passage.
    pub line: Span,
    /// Unclear if it can be read in more than one way. Never pick one for the person.
    pub value: Value<When>,
    pub meaning: Option<Meaning>,
    /// Finds the same date again after the document was read again. It changes when its line changes, so a
    /// correction is dropped rather than put on another date.
    pub key: i64,
}

/// What was found in one document. It holds no other text than the names, and the places of the rest.
#[derive(Clone, PartialEq, Eq)]
pub struct Facts {
    pub file: i64,
    pub names: Vec<Named>,
    /// In the order of the document.
    pub dates: Vec<FoundDate>,
    /// There was more than [`Limits`] allow.
    pub truncated: bool,
}

/// Only how many there are.
impl fmt::Debug for Facts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Facts")
            .field("file", &self.file)
            .field("names", &self.names.len())
            .field("dates", &self.dates.len())
            .field("truncated", &self.truncated)
            .finish()
    }
}

/// Reads one document. `cancelled` is asked every few hundred words.
///
/// Give it the passages as they are stored: a name or date that is cut in two between passages is missed.
pub fn read(
    document: &Document<'_>,
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Facts, Reason> {
    let end = Instant::now().checked_add(limits.time);
    let left = || {
        end.map_or(limits.time, |end| {
            end.saturating_duration_since(Instant::now())
        })
    };
    let stop = || {
        if cancelled() {
            Err(Reason::Cancelled)
        } else if left().is_zero() {
            Err(Reason::TimedOut)
        } else {
            Ok(())
        }
    };
    let mut facts = Facts {
        file: document.file,
        names: Vec::new(),
        dates: Vec::new(),
        truncated: false,
    };
    let mut names = Names {
        limits,
        places: HashMap::new(),
    };
    let mut lines: HashMap<u64, u32> = HashMap::new();
    let mut taken = Vec::with_capacity(document.passages.len());

    for passage in document.passages {
        stop()?;
        let found = fields::find(
            passage.text,
            &fields::Limits {
                time: left(),
                ..fields::Limits::default()
            },
            cancelled,
        )?;
        facts.truncated |= found.truncated;
        let source = |span| Source {
            file: document.file,
            passage: passage.id,
            span,
        };

        let mut spans: Vec<Span> = Vec::new();
        for organisation in &found.organisations {
            let written = &passage.text[organisation.span.range()];
            spans.push(organisation.span);
            names.add(
                &mut facts,
                Kind::Organisation,
                written,
                How::Organisation(organisation.basis),
                organisation.sure,
                source(organisation.span),
            );
        }
        let organisations = spans.len();
        names::find(passage.text, |person| {
            // Both lists are in the order of the text.
            let at = spans[..organisations].partition_point(|span| span.end <= person.span.start);
            if !spans[..organisations]
                .get(at)
                .is_some_and(|span| span.start < person.span.end)
            {
                spans.push(person.span);
                names.add(
                    &mut facts,
                    Kind::Person,
                    &passage.text[person.span.range()],
                    person.how,
                    person.sure,
                    source(person.span),
                );
            }
            stop().is_ok()
        });
        stop()?;
        spans.sort_unstable();
        taken.push(spans);

        let mut previous: Option<(Span, Option<Meaning>)> = None;
        for (at, date) in found.dates.iter().enumerate() {
            if at.is_multiple_of(64) {
                stop()?;
            }
            if facts.dates.len() >= limits.dates {
                facts.truncated = true;
                break;
            }
            let text = passage.text;
            let line = events::line(text, date.span);
            let previous_here = previous.filter(|(span, _)| span.end > line.start);
            let before = Span {
                start: previous_here.map_or(line.start, |(span, _)| span.end),
                end: date.span.start,
            };
            let after = Span {
                start: date.span.end,
                end: line.end,
            };
            let is_last = found
                .dates
                .get(at + 1)
                .is_none_or(|next| next.span.start >= line.end);
            let words = |span: Span| words::list(&text[span.range()]);
            let after = is_last.then(|| words(after));
            let meaning = events::meaning(
                &words(before),
                previous_here.map(|(_, meaning)| meaning),
                after.as_deref(),
            );
            previous = Some((date.span, meaning));

            let same = words::hash(&[&text[line.range()], &text[date.span.range()]]);
            let nth = lines.entry(same).or_default();
            *nth += 1;
            facts.dates.push(FoundDate {
                source: source(date.span),
                line,
                value: date.value.clone(),
                meaning,
                key: words::hash(&[&same.to_string(), &nth.to_string()]).cast_signed(),
            });
        }
    }

    let mut words = 0_u32;
    let topics = topics::find(document.file, document.passages, &taken, || {
        words = words.wrapping_add(1);
        if words.is_multiple_of(512) {
            stop()
        } else {
            Ok(())
        }
    })?;
    facts.names.extend(topics.into_iter().map(|topic| Named {
        kind: Kind::Topic,
        name: topic.key.clone(),
        key: topic.key,
        how: How::Repeated,
        sure: false,
        count: topic.count,
        sources: vec![topic.source],
    }));
    Ok(facts)
}

struct Names<'a> {
    limits: &'a Limits,
    /// Where each name is in the facts.
    places: HashMap<(Kind, String), usize>,
}

impl Names<'_> {
    fn add(
        &mut self,
        facts: &mut Facts,
        kind: Kind,
        written: &str,
        how: How,
        sure: bool,
        source: Source,
    ) {
        let key = key(kind, written);
        if key.is_empty() {
            return;
        }
        if let Some(&at) = self.places.get(&(kind, key.clone())) {
            let named = &mut facts.names[at];
            named.count = named.count.saturating_add(1);
            if sure && !named.sure {
                named.sure = true;
                named.how = how;
            }
            if named.sources.len() < self.limits.places {
                named.sources.push(source);
            }
            return;
        }
        if facts.names.len() >= self.limits.names {
            facts.truncated = true;
            return;
        }
        self.places.insert((kind, key.clone()), facts.names.len());
        facts.names.push(Named {
            kind,
            key,
            // Line breaks inside a name are only layout.
            name: written.split_whitespace().collect::<Vec<_>>().join(" "),
            how,
            sure,
            count: 1,
            sources: vec![source],
        });
    }
}

/// Only spelling is evened out. "Harbour Print LLP" and "Harbour Print Pvt. Ltd." stay two organisations.
pub(crate) fn key(kind: Kind, written: &str) -> String {
    let mut all = words::list(written);
    if kind == Kind::Organisation {
        if all.len() > 1 && all[0] == "the" {
            all.remove(0);
        }
        for word in &mut all {
            let long = match word.as_str() {
                "pvt" => "private",
                "ltd" => "limited",
                "co" => "company",
                "corp" => "corporation",
                "inc" => "incorporated",
                "प्रा" => "प्राइवेट",
                "लि" => "लिमिटेड",
                _ => continue,
            };
            *word = long.to_owned();
        }
    }
    all.join(" ")
}
