//! DOC-09, KNW-04, KNW-06, KNW-07 and ADV-03: names, dates and amounts in documents, what is due, and checks
//! of a set of documents against the person's own list.
//!
//! The rules are in `nearfold_knowledge` and `nearfold_fields`. They read the text that is already in the
//! index. What they find is kept in memory only, so nothing new about a document is stored; only the dates
//! the person corrected and the reminders they made are.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::groups;
use crate::scanner::lock;
use crate::search;
use crate::types::FileRow;
use nearfold_fields as fields;
use nearfold_knowledge::{
    Because, DateCorrection, DateFix, Day, Document, Facts, FoundDate, Group, Item, Kind, Library,
    Limits, Meaning, Node, Passage, Reminder, Source, SourceState, State, Value, When, check,
    deadlines, due, look, timeline,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The most documents looked at, the newest first. The result says when there are more.
const DOCUMENTS: usize = 20_000;
/// The most boxes of the graph. More cannot be told apart.
const NODES: usize = 18;
/// The most entries of one list.
const LISTED: usize = 500;
/// The most of a line of a document that is shown.
const LINE: usize = 240;

#[derive(Default)]
pub(crate) struct Knowledge {
    /// What was found in each file, and the newest passage it was found in.
    cache: Mutex<HashMap<i64, (i64, Arc<Facts>)>>,
    closed: AtomicBool,
}

impl Knowledge {
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
}

/// A line of a document: the evidence for what is shown with it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub file: FileRow,
    pub line: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityRow {
    pub key: String,
    pub name: String,
    pub sure: bool,
    pub files: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entities {
    pub items: Vec<EntityRow>,
    pub total: i64,
    /// Not every document was looked at.
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DateRow {
    pub evidence: Evidence,
    /// A number too large for the interface to hold, so as text.
    pub key: String,
    /// `2026-04-03`, `2026-04` or `--04-03`.
    pub day: String,
    pub meaning: Option<&'static str>,
    pub corrected: bool,
}

/// A date with more than one reading, or without a year.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDate {
    pub evidence: Evidence,
    /// A number too large for the interface to hold, so as text.
    pub key: String,
    pub readings: Vec<String>,
    pub meaning: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineList {
    pub events: Vec<DateRow>,
    pub open: Vec<OpenDate>,
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeadlineRow {
    pub evidence: Evidence,
    /// A number too large for the interface to hold, so as text.
    pub key: String,
    /// `None`: the date is unclear and has to be corrected first.
    pub day: Option<String>,
    pub meaning: Option<&'static str>,
    pub days_before: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeRow {
    pub file: FileRow,
    /// A number too large for the interface to hold, so as text.
    pub key: String,
    pub day: String,
    pub days_left: i32,
    /// `None`: the line it was made for is no longer in the file.
    pub line: Option<String>,
    pub corrected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deadlines {
    pub due: Vec<NoticeRow>,
    pub upcoming: Vec<DeadlineRow>,
    pub cut: bool,
}

/// One entry of the person's list.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckItem {
    /// Any one of these names the document.
    pub words: Vec<String>,
    pub count: u16,
    pub most_months: Option<u32>,
    pub must_be_valid: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    /// `present`, `missing`, `tooFew`, `old`, `ended` or `dateUnknown`.
    pub state: &'static str,
    pub months: Option<u32>,
    pub ended: Option<String>,
    pub found: Vec<FileRow>,
    pub mentioned: Vec<FileRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactValue {
    /// Every reading that the rules know. More than one means unclear.
    pub readings: Vec<String>,
    pub line: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedFile {
    pub file: FileRow,
    pub because: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFacts {
    pub dates: Vec<FactValue>,
    pub amounts: Vec<FactValue>,
    pub organisations: Vec<FactValue>,
    pub related: Vec<RelatedFile>,
}

/// Something that the graph can show in its middle.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GraphPoint {
    File {
        file_id: i64,
    },
    /// `of` is `organisation`, `person` or `topic`.
    Name {
        of: String,
        key: String,
    },
    Date {
        file_id: i64,
        key: String,
    },
    /// A tag or a collection.
    Group {
        group_id: i64,
    },
}

/// Leaves the name out.
impl std::fmt::Debug for GraphPoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::File { .. } => "File",
            Self::Name { .. } => "Name",
            Self::Date { .. } => "Date",
            Self::Group { .. } => "Group",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    pub point: GraphPoint,
    /// A file's or group's name, a name in a document, or a day as in the other lists.
    pub label: String,
    /// How many connections it is away from the middle.
    pub step: usize,
}

/// A connection, with the line of the document that it comes from. Without one, the file is in the group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub one: usize,
    pub other: usize,
    pub evidence: Option<Evidence>,
    pub sure: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphView {
    /// The middle is the first one.
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// There is more than is shown, or not every document was looked at.
    pub cut: bool,
}

impl Engine {
    /// What is around a file, name, date, tag or collection, in up to two steps.
    pub fn knowledge_graph(&self, middle: &GraphPoint) -> Result<GraphView> {
        let start = match middle {
            GraphPoint::File { file_id } => Node::File(*file_id),
            GraphPoint::Name { of, key } => Node::Name {
                kind: kind_of(of)?,
                key: key.clone(),
            },
            GraphPoint::Date { file_id, key } => Node::Date {
                file: *file_id,
                key: parse_key(key)?,
            },
            GraphPoint::Group { group_id } => Node::Group(*group_id),
        };
        let (facts, cut) = self.facts()?;
        self.with(|index| {
            index.read_with(|connection| {
                let (dates, groups) = (corrections(connection)?, marked_groups(connection)?);
                let library = Library::new(facts.iter().map(Arc::as_ref), &[], &dates, &groups);
                show_graph(
                    connection,
                    &library,
                    &facts,
                    &library.graph(start, 2, NODES),
                    cut,
                )
            })
        })
    }

    pub fn knowledge_entities(&self, kind: &str) -> Result<Entities> {
        let kind = kind_of(kind)?;
        let (facts, cut) = self.facts()?;
        let dates = self.with(|index| index.read_with(corrections))?;
        let library = Library::new(facts.iter().map(Arc::as_ref), &[], &dates, &[]);
        let all = library.entities(kind);
        Ok(Entities {
            total: all.len() as i64,
            items: all
                .iter()
                .take(LISTED)
                .map(|entity| EntityRow {
                    key: entity.key.clone(),
                    name: entity.name().to_owned(),
                    sure: entity.sure(),
                    files: entity.files.len() as i64,
                })
                .collect(),
            cut,
        })
    }

    /// The files that name it, each with the line.
    pub fn knowledge_entity(&self, kind: &str, key: &str) -> Result<Vec<Evidence>> {
        let kind = kind_of(kind)?;
        let (facts, _) = self.facts()?;
        let library = Library::new(facts.iter().map(Arc::as_ref), &[], &[], &[]);
        let Some(entity) = library.entity(kind, key) else {
            return Ok(Vec::new());
        };
        let sources: Vec<Source> = entity
            .files
            .iter()
            .take(LISTED)
            .filter_map(|(_, named)| named.sources.first().copied())
            .collect();
        self.with(|index| {
            index.read_with(|connection| {
                Ok(sources
                    .into_iter()
                    .filter_map(|source| evidence(connection, source))
                    .collect())
            })
        })
    }

    /// Without `all`, only dates with a known meaning, and no dates of birth.
    pub fn knowledge_timeline(&self, all: bool) -> Result<TimelineList> {
        let (facts, cut) = self.facts()?;
        self.with(|index| {
            index.read_with(|connection| {
                let fixes = corrections(connection)?;
                let found = timeline(facts.iter().map(Arc::as_ref), &fixes, all);
                // The latest are shown if there are too many.
                let skip = found.events.len().saturating_sub(LISTED);
                let events = found
                    .events
                    .iter()
                    .skip(skip)
                    .filter_map(|event| {
                        Some(DateRow {
                            evidence: line_of(connection, event.found)?,
                            key: event.found.key.to_string(),
                            day: event.when.to_string(),
                            meaning: event.found.meaning.map(meaning),
                            corrected: event.corrected,
                        })
                    })
                    .collect();
                let open = found
                    .open
                    .iter()
                    .take(LISTED)
                    .filter_map(|found| {
                        Some(OpenDate {
                            evidence: line_of(connection, found)?,
                            key: found.key.to_string(),
                            readings: readings(&found.value),
                            meaning: found.meaning.map(meaning),
                        })
                    })
                    .collect();
                Ok(TimelineList {
                    events,
                    open,
                    cut: cut || skip > 0,
                })
            })
        })
    }

    /// Says what a date really is: a day, that it is no date, or with `clear` nothing any more.
    pub fn correct_date(&self, file: i64, key: &str, day: Option<&str>, clear: bool) -> Result<()> {
        let key = parse_key(key)?;
        if let Some(day) = day.filter(|_| !clear) {
            parse_day(day).ok_or_else(|| Error::invalid("That day does not exist."))?;
        }
        self.with(|index| {
            index.change(|connection| {
                person(connection, file, |transaction, marked| {
                    if clear {
                        transaction.execute(
                            "DELETE FROM date_corrections WHERE marked_id = ?1 AND key = ?2",
                            (marked, key),
                        )?;
                    } else {
                        transaction.execute(
                            "INSERT OR REPLACE INTO date_corrections (marked_id, key, day) VALUES (?1, ?2, ?3)",
                            (marked, key, day),
                        )?;
                    }
                    Ok(())
                })
            })
        })
    }

    /// Makes a reminder for a deadline, or with `None` removes it. There is none until the person makes it.
    pub fn set_reminder(&self, file: i64, key: &str, days_before: Option<u16>) -> Result<()> {
        let key = parse_key(key)?;
        let made = match days_before {
            None => None,
            Some(days_before) => {
                let (facts, _) = self.facts()?;
                let fixes = self.with(|index| index.read_with(corrections))?;
                let today = today();
                let found = deadlines(facts.iter().map(Arc::as_ref), &fixes, today)
                    .into_iter()
                    .find(|one| one.found.source.file == file && one.found.key == key)
                    .and_then(|one| one.remind(days_before))
                    .ok_or_else(|| {
                        Error::invalid("This date is not known well enough for a reminder.")
                    })?;
                Some(found)
            }
        };
        self.with(|index| {
            index.change(|connection| {
                person(connection, file, |transaction, marked| {
                    match made {
                        Some(reminder) => transaction.execute(
                            "INSERT OR REPLACE INTO reminders (marked_id, key, day, days_before)
                             VALUES (?1, ?2, ?3, ?4)",
                            (marked, key, reminder.day.to_string(), reminder.days_before),
                        )?,
                        None => transaction.execute(
                            "DELETE FROM reminders WHERE marked_id = ?1 AND key = ?2",
                            (marked, key),
                        )?,
                    };
                    Ok(())
                })
            })
        })
    }

    pub fn knowledge_deadlines(&self) -> Result<Deadlines> {
        let (facts, cut) = self.facts()?;
        self.with(|index| {
            index.read_with(|connection| {
                let fixes = corrections(connection)?;
                let reminders = reminders(connection)?;
                let today = today();
                let all = || facts.iter().map(Arc::as_ref);
                let by_key: HashMap<(i64, i64), &FoundDate> = all()
                    .flat_map(|facts| &facts.dates)
                    .map(|found| ((found.source.file, found.key), found))
                    .collect();
                let notices = due(&reminders, all(), &fixes, today)
                    .into_iter()
                    .filter_map(|notice| {
                        let Reminder { file, key, day, .. } = notice.reminder;
                        let line = match notice.source {
                            SourceState::NotFound => None,
                            _ => by_key
                                .get(&(file, key))
                                .and_then(|found| line_of(connection, found)),
                        };
                        Some(NoticeRow {
                            file: row(connection, file)?,
                            key: key.to_string(),
                            day: day.to_string(),
                            days_left: notice.days_left,
                            line: line.map(|evidence| evidence.line),
                            corrected: matches!(notice.source, SourceState::Corrected { .. }),
                        })
                    })
                    .collect();
                let upcoming = deadlines(all(), &fixes, today)
                    .into_iter()
                    .take(LISTED)
                    .filter_map(|one| {
                        let file = one.found.source.file;
                        Some(DeadlineRow {
                            evidence: line_of(connection, one.found)?,
                            key: one.found.key.to_string(),
                            day: one.day.map(|day| day.to_string()),
                            meaning: one.found.meaning.map(meaning),
                            days_before: reminders
                                .iter()
                                .find(|each| each.file == file && each.key == one.found.key)
                                .map(|each| each.days_before),
                        })
                    })
                    .collect();
                Ok(Deadlines {
                    due: notices,
                    upcoming,
                    cut,
                })
            })
        })
    }

    /// Compares every document with the person's list. A check to help, not legal or financial advice.
    pub fn check_documents(&self, items: &[CheckItem]) -> Result<Vec<CheckResult>> {
        if items.is_empty() || items.len() > 50 || items.iter().any(|item| item.words.len() > 20) {
            return Err(Error::invalid("A list has from 1 to 50 lines."));
        }
        let items: Vec<Item> = items
            .iter()
            .map(|item| Item {
                words: item
                    .words
                    .iter()
                    .map(|word| word.chars().take(100).collect())
                    .collect(),
                count: item.count,
                most_months: item.most_months,
                must_be_valid: item.must_be_valid,
            })
            .collect();
        let (facts, _) = self.facts()?;
        let today = today();
        let mut hits = Vec::new();
        for facts in &facts {
            let Some((name, changed, passages)) = self.with(|index| {
                index.read_with(|connection| {
                    let file: Option<(String, Option<i64>)> = connection
                        .query_row(
                            "SELECT name, modified_ns FROM files WHERE id = ?1",
                            [facts.file],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .optional()?;
                    let Some((name, changed)) = file else {
                        return Ok(None);
                    };
                    Ok(Some((name, changed, passages(connection, facts.file)?)))
                })
            })?
            else {
                continue;
            };
            let passages: Vec<Passage<'_>> = passages
                .iter()
                .map(|(id, text)| Passage { id: *id, text })
                .collect();
            let document = Document {
                file: facts.file,
                passages: &passages,
            };
            let changed = changed.and_then(|ns| day_of(ns / 1_000_000_000));
            hits.extend(look(&items, &name, changed, &document, facts, today));
        }
        let checked = check(&items, &hits, today);
        self.with(|index| {
            index.read_with(|connection| {
                Ok(checked
                    .into_iter()
                    .map(|one| {
                        let files = |hits: &[nearfold_knowledge::Hit]| {
                            hits.iter()
                                .take(20)
                                .filter_map(|hit| row(connection, hit.file))
                                .collect()
                        };
                        let (state, months, ended) = match one.state {
                            State::Present => ("present", None, None),
                            State::Missing => ("missing", None, None),
                            State::TooFew { .. } => ("tooFew", None, None),
                            State::Old { months } => ("old", Some(months), None),
                            State::Ended { on } => ("ended", None, Some(on.to_string())),
                            State::DateUnknown => ("dateUnknown", None, None),
                        };
                        CheckResult {
                            state,
                            months,
                            ended,
                            found: files(&one.found),
                            mentioned: files(&one.mentioned),
                        }
                    })
                    .collect())
            })
        })
    }

    /// What one document says, and which files have something in common with it.
    pub fn file_facts(&self, id: i64) -> Result<FileFacts> {
        let text = self.with(|index| index.read_with(|connection| passages(connection, id)))?;
        if text.is_empty() {
            return Ok(FileFacts::default());
        }
        let (facts, _) = self.facts()?;
        let library = Library::new(facts.iter().map(Arc::as_ref), &[], &[], &[]);
        let related = library.related(id, 8);
        let mut found = FileFacts::default();
        for (_, text) in &text {
            let Ok(fields) = fields::find(text, &fields::Limits::default(), &|| false) else {
                continue;
            };
            for date in fields.dates {
                // Dates of birth stay out of sight.
                if facts.iter().any(|facts| {
                    facts.file == id
                        && facts.dates.iter().any(|one| {
                            one.meaning == Some(Meaning::Birth)
                                && line(text, date.span) == line(text, one.source.span)
                        })
                }) {
                    continue;
                }
                push(
                    &mut found.dates,
                    readings(&date.value),
                    line(text, date.span),
                );
            }
            for amount in fields.amounts {
                let money = |value: &fields::Decimal| money(amount.currency, &value.to_string());
                let readings = match &amount.value {
                    fields::Value::Clear(value) => vec![money(value)],
                    fields::Value::Unclear(values) => values.iter().map(money).collect(),
                };
                push(&mut found.amounts, readings, line(text, amount.span));
            }
            for organisation in fields.organisations {
                let name = text
                    .get(organisation.span.range())
                    .unwrap_or_default()
                    .to_owned();
                push(
                    &mut found.organisations,
                    vec![name],
                    line(text, organisation.span),
                );
            }
        }
        found.related = self.with(|index| {
            index.read_with(|connection| {
                Ok(related
                    .into_iter()
                    .filter_map(|one| {
                        let mut because: Vec<String> = one
                            .because
                            .iter()
                            .filter_map(|shared| {
                                let entity = library.entity(shared.kind, &shared.key)?;
                                Some(entity.name().to_owned())
                            })
                            .collect();
                        because.truncate(5);
                        Some(RelatedFile {
                            file: row(connection, one.file)?,
                            because,
                        })
                    })
                    .collect())
            })
        })?;
        Ok(found)
    }

    /// The facts of every document, read again only where the text changed. True if some are left out.
    fn facts(&self) -> Result<(Vec<Arc<Facts>>, bool)> {
        let state = self.knowledge();
        let files: Vec<(i64, i64)> = self.with(|index| {
            index.read_with(|connection| {
                let files = connection
                    .prepare_cached(
                        "SELECT p.file_id, max(p.id) FROM passages p JOIN files f ON f.id = p.file_id
                         WHERE p.inside IS NULL AND f.missing_ns IS NULL
                         GROUP BY p.file_id ORDER BY max(f.modified_ns) DESC, p.file_id LIMIT ?1",
                    )?
                    .query_map([DOCUMENTS as i64 + 1], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(files)
            })
        })?;
        let cut = files.len() > DOCUMENTS;
        // One at a time: a second caller waits and then finds the work done.
        let mut cache = lock(&state.cache);
        let mut kept = HashMap::new();
        let mut all = Vec::new();
        for (file, newest) in files.into_iter().take(DOCUMENTS) {
            if state.closed.load(Ordering::Acquire) {
                return Err(Error::invalid("Nearfold is closing."));
            }
            let facts = match cache.remove(&file) {
                Some((known, facts)) if known == newest => facts,
                _ => {
                    let text = self
                        .with(|index| index.read_with(|connection| passages(connection, file)))?;
                    let passages: Vec<Passage<'_>> = text
                        .iter()
                        .map(|(id, text)| Passage { id: *id, text })
                        .collect();
                    let document = Document {
                        file,
                        passages: &passages,
                    };
                    let stop = || state.closed.load(Ordering::Acquire);
                    // A document that cannot be read has no facts.
                    let facts = nearfold_knowledge::read(&document, &Limits::default(), &stop)
                        .unwrap_or_else(|_| Facts {
                            file,
                            names: Vec::new(),
                            dates: Vec::new(),
                            truncated: true,
                        });
                    Arc::new(facts)
                }
            };
            all.push(Arc::clone(&facts));
            kept.insert(file, (newest, facts));
        }
        *cache = kept;
        Ok((all, cut))
    }
}

/// The files in each tag and collection, as far as they are there.
fn marked_groups(connection: &Connection) -> Result<Vec<Group>> {
    let mut groups: Vec<Group> = Vec::new();
    let mut select = connection.prepare_cached(
        "SELECT g.group_id, m.file_id FROM group_files g JOIN marked_files m ON m.id = g.marked_id
         JOIN files f ON f.id = m.file_id WHERE f.missing_ns IS NULL ORDER BY g.group_id, m.file_id",
    )?;
    let mut rows = select.query([])?;
    while let Some(row) = rows.next()? {
        let (id, file) = (row.get(0)?, row.get(1)?);
        match groups.last_mut().filter(|last| last.id == id) {
            Some(last) => last.files.push(file),
            None => groups.push(Group {
                id,
                files: vec![file],
            }),
        }
    }
    Ok(groups)
}

/// The graph in words. What is gone from the index since the facts were read is left out.
fn show_graph(
    connection: &Connection,
    library: &Library<'_>,
    facts: &[Arc<Facts>],
    graph: &nearfold_knowledge::Graph,
    cut: bool,
) -> Result<GraphView> {
    let mut steps = vec![usize::MAX; graph.nodes.len()];
    if let Some(first) = steps.first_mut() {
        *first = 0;
    }
    // Nearer nodes come first, so one pass finds every distance.
    for edge in &graph.edges {
        let step = steps[edge.one].min(steps[edge.other]).saturating_add(1);
        steps[edge.one] = steps[edge.one].min(step);
        steps[edge.other] = steps[edge.other].min(step);
    }
    let mut places = vec![None; graph.nodes.len()];
    let mut nodes = Vec::new();
    for (at, node) in graph.nodes.iter().enumerate() {
        let found = match node {
            Node::File(id) => {
                row(connection, *id).map(|file| (GraphPoint::File { file_id: *id }, file.name))
            }
            Node::Name { kind, key } => library.entity(*kind, key).map(|entity| {
                let of = match kind {
                    Kind::Organisation => "organisation",
                    Kind::Person => "person",
                    Kind::Topic => "topic",
                };
                let key = key.clone();
                (
                    GraphPoint::Name {
                        of: of.to_owned(),
                        key,
                    },
                    entity.name().to_owned(),
                )
            }),
            Node::Date { file, key } => facts
                .iter()
                .find(|one| one.file == *file)
                .and_then(|one| one.dates.iter().find(|date| date.key == *key))
                .map(|date| {
                    let point = GraphPoint::Date {
                        file_id: *file,
                        key: key.to_string(),
                    };
                    let label = readings(&date.value).join(" / ");
                    let label = match date.meaning {
                        Some(what) => format!("{label} {}", meaning(what)),
                        None => label,
                    };
                    (point, label)
                }),
            Node::Group(id) => connection
                .query_row("SELECT name FROM file_groups WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .optional()?
                .map(|name| (GraphPoint::Group { group_id: *id }, name)),
        };
        if let Some((point, label)) = found {
            places[at] = Some(nodes.len());
            nodes.push(GraphNode {
                point,
                label,
                step: steps[at],
            });
        } else if at == 0 {
            // Nothing can be around what is gone.
            break;
        }
    }
    let edges = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (evidence, sure) = match edge.because {
                Because::Text { source, sure } => (Some(evidence(connection, source)?), sure),
                Because::InGroup => (None, true),
            };
            Some(GraphEdge {
                one: places[edge.one]?,
                other: places[edge.other]?,
                evidence,
                sure,
            })
        })
        .collect();
    Ok(GraphView {
        nodes,
        edges,
        cut: cut || graph.cut,
    })
}

/// The text of a document itself, not of what is inside a ZIP file.
fn passages(connection: &Connection, file: i64) -> Result<Vec<(i64, String)>> {
    let found = connection
        .prepare_cached(
            "SELECT id, text FROM passages WHERE file_id = ?1 AND inside IS NULL ORDER BY id",
        )?
        .query_map([file], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(found)
}

fn row(connection: &Connection, file: i64) -> Option<FileRow> {
    let mut select = connection.prepare_cached(search::ONE_FILE).ok()?;
    select.query_row([file], search::read_row).ok()
}

/// The line around a place, cut to a length that can be shown.
fn line(text: &str, span: fields::Span) -> String {
    let start = span.start.min(text.len());
    let end = span.end.min(text.len());
    let (Some(before), Some(after)) = (text.get(..start), text.get(end..)) else {
        return String::new();
    };
    let from = before.rfind('\n').map_or(0, |at| at + 1);
    let to = after.find('\n').map_or(text.len(), |at| end + at);
    let near = before[from..]
        .chars()
        .rev()
        .take(LINE / 2)
        .map(char::len_utf8)
        .sum::<usize>();
    text[start - near..to].trim().chars().take(LINE).collect()
}

fn evidence(connection: &Connection, source: Source) -> Option<Evidence> {
    let text: String = connection
        .query_row(
            "SELECT text FROM passages WHERE id = ?1 AND file_id = ?2",
            (source.passage, source.file),
            |row| row.get(0),
        )
        .ok()?;
    Some(Evidence {
        file: row(connection, source.file)?,
        line: line(&text, source.span),
    })
}

fn line_of(connection: &Connection, found: &FoundDate) -> Option<Evidence> {
    evidence(connection, found.source)
}

fn push(list: &mut Vec<FactValue>, readings: Vec<String>, line: String) {
    if list.len() < 30 && !list.iter().any(|one| one.readings == readings) {
        list.push(FactValue { readings, line });
    }
}

fn readings(value: &Value<When>) -> Vec<String> {
    match value {
        Value::Clear(when) => vec![when.to_string()],
        Value::Unclear(all) => all.iter().map(When::to_string).collect(),
    }
}

fn currency(currency: fields::Currency) -> &'static str {
    match currency {
        fields::Currency::Rupee => "₹",
        fields::Currency::Dollar => "$",
        fields::Currency::Euro => "€",
        fields::Currency::Pound => "£",
    }
}

/// As it is usually written: "$1,240.50", and "₹1,25,000" for rupees.
fn money(of: Option<fields::Currency>, value: &str) -> String {
    let (minus, value) = value
        .strip_prefix('-')
        .map_or(("", value), |rest| ("-", rest));
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    // Thousands first. After them, rupees go on in groups of two.
    let next = if of.is_some_and(|of| of != fields::Currency::Rupee) {
        3
    } else {
        2
    };
    let mut grouped = String::new();
    for (at, digit) in whole.chars().enumerate() {
        let left = whole.len() - at;
        if at > 0 && left >= 3 && (left - 3).is_multiple_of(next) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = of.map_or("", currency);
    match part.len() {
        0 => format!("{minus}{sign}{grouped}"),
        // Nobody writes "0.5" for fifty cents.
        1 => format!("{minus}{sign}{grouped}.{part}0"),
        _ => format!("{minus}{sign}{grouped}.{part}"),
    }
}

fn meaning(meaning: Meaning) -> &'static str {
    match meaning {
        Meaning::Due => "due",
        Meaning::Ends => "ends",
        Meaning::Renews => "renews",
        Meaning::Starts => "starts",
        Meaning::Issued => "issued",
        Meaning::Signed => "signed",
        Meaning::Settled => "paid or received",
        Meaning::Birth => "birth",
    }
}

fn kind_of(kind: &str) -> Result<Kind> {
    match kind {
        "organisation" => Ok(Kind::Organisation),
        "person" => Ok(Kind::Person),
        "topic" => Ok(Kind::Topic),
        _ => Err(Error::invalid("There is no such list.")),
    }
}

fn parse_key(key: &str) -> Result<i64> {
    key.parse()
        .map_err(|_| Error::invalid("That date could not be found."))
}

fn parse_day(text: &str) -> Option<Day> {
    let mut parts = text.split('-');
    let day = Day::new(
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    )?;
    parts.next().is_none().then_some(day)
}

/// The day of the calendar, in UTC, of a time in seconds since 1970.
fn day_of(seconds: i64) -> Option<Day> {
    // Howard Hinnant's way from a count of days to a date.
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Day::new(
        year.try_into().ok()?,
        month.try_into().ok()?,
        day.try_into().ok()?,
    )
}

fn today() -> Day {
    let seconds = crate::platform::now_ns() / 1_000_000_000;
    day_of(seconds).unwrap_or_else(|| Day::new(1970, 1, 1).expect("a real day"))
}

fn corrections(connection: &Connection) -> Result<Vec<DateCorrection>> {
    let found = connection
        .prepare_cached(
            "SELECT m.file_id, c.key, c.day FROM date_corrections c
             JOIN marked_files m ON m.id = c.marked_id WHERE m.file_id IS NOT NULL",
        )?
        .query_map([], |row| {
            let day: Option<String> = row.get(2)?;
            let fix = day
                .as_deref()
                .and_then(parse_day)
                .map_or(DateFix::NotADate, |day| {
                    DateFix::Becomes(When::Day {
                        year: day.year(),
                        month: day.month(),
                        day: day.day(),
                    })
                });
            Ok(DateCorrection {
                file: row.get(0)?,
                key: row.get(1)?,
                fix,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(found)
}

fn reminders(connection: &Connection) -> Result<Vec<Reminder>> {
    let found: Vec<(i64, i64, String, u16)> = connection
        .prepare_cached(
            "SELECT m.file_id, r.key, r.day, r.days_before FROM reminders r
             JOIN marked_files m ON m.id = r.marked_id WHERE m.file_id IS NOT NULL",
        )?
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(found
        .into_iter()
        .filter_map(|(file, key, day, days_before)| {
            Some(Reminder {
                file,
                key,
                day: parse_day(&day)?,
                days_before,
            })
        })
        .collect())
}

/// Changes what the person said about one file, keeping it with the file when that is moved.
fn person(
    connection: &Connection,
    file: i64,
    change: impl FnOnce(&Transaction<'_>, i64) -> Result<()>,
) -> Result<()> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let marked = groups::mark(&transaction, file)?;
    change(&transaction, marked)?;
    groups::forget_unused(&transaction)?;
    Ok(transaction.commit()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_written_as_people_write_them() {
        use fields::Currency::{Dollar, Rupee};
        for (of, value, written) in [
            (Some(Dollar), "1240.5", "$1,240.50"),
            (Some(Dollar), "1234567", "$1,234,567"),
            (Some(Dollar), "0.125", "$0.125"),
            (Some(Dollar), "-999", "-$999"),
            (Some(Rupee), "2350", "₹2,350"),
            (Some(Rupee), "12500000", "₹1,25,00,000"),
            (None, "250000", "2,50,000"),
        ] {
            assert_eq!(money(of, value), written);
        }
    }

    #[test]
    fn days_are_counted_right_and_lines_are_cut_at_letters() {
        assert_eq!(day_of(0).unwrap().to_string(), "1970-01-01");
        assert_eq!(day_of(1_798_675_200).unwrap().to_string(), "2026-12-31");
        assert_eq!(day_of(951_782_400).unwrap().to_string(), "2000-02-29");
        let text = format!("first\n{} due 2026-01-01 क\nlast", "क".repeat(300));
        let at = text.find("2026").unwrap();
        let shown = line(
            &text,
            fields::Span {
                start: at,
                end: at + 10,
            },
        );
        assert!(shown.ends_with("due 2026-01-01 क") && shown.chars().count() <= LINE);
    }
}
