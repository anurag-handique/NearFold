//! Puts files together, the strongest reasons first.

use crate::name::{self, Mark, Name, Stage};
use crate::{File, Pair};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Wording in common that is enough when the titles are the same. A starting point, not a measured optimum.
const SAME_TITLE: u8 = 60;
/// When one title only has more words than the other, as in "proposal" and "project proposal".
const LONGER_TITLE: u8 = 90;

/// What the person said about two files. It wins over every rule here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// They are never in one group.
    Apart(i64, i64),
    /// They are in one group, unless that would join two files that are kept apart.
    Together(i64, i64),
}

/// Why a file is in its group: what it has in common with the file `with`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reason {
    pub with: i64,
    /// `None` when only the person's decision joined them.
    pub percent: Option<u8>,
    pub same_text: bool,
    /// The names differ only in version marks.
    pub same_title: bool,
    pub by_person: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub file: i64,
    /// What its name says, in the order of the name.
    pub marks: Vec<Mark>,
    /// The strongest one.
    pub reason: Reason,
}

/// Something to look at before relying on a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// The file with the highest number was changed before one with a lower number.
    NumberAndDateDisagree { highest: i64, newest: i64 },
    /// A file called "final" or "signed" was changed before another one of the group.
    ChangedAfterFinal { last: i64, newer: i64 },
    /// More than one is called "final".
    SeveralFinal,
}

/// Likely versions of one document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Numbered ones first, by number, then the rest by date. The order does not say which one is right.
    pub members: Vec<Member>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// Files that belong together so far.
struct Cluster {
    members: Vec<usize>,
    /// The longest title in it.
    title: String,
    words: Vec<String>,
    /// Of the documents in it that have numbers.
    numbers: Vec<String>,
}

struct Link {
    one: usize,
    other: usize,
    percent: Option<u8>,
    same_text: bool,
    same_title: bool,
    by_person: bool,
}

/// Groups the files. Pairs and decisions about files that are not given are ignored, and a file is in one
/// group at most. `cancelled` is asked from time to time.
pub fn group(
    files: &[File<'_>],
    pairs: &[Pair],
    decisions: &[Decision],
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Group>, Cancelled> {
    let names = names(files);
    let place: HashMap<i64, usize> = files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.id, at))
        .collect();
    let both = |one: i64, other: i64| Some((*place.get(&one)?, *place.get(&other)?));

    let mut apart: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut links = Vec::new();
    for decision in decisions {
        match *decision {
            Decision::Apart(one, other) => {
                if let Some((one, other)) = both(one, other) {
                    apart.entry(one).or_default().push(other);
                    apart.entry(other).or_default().push(one);
                }
            }
            Decision::Together(one, other) => {
                if let Some((one, other)) = both(one, other).filter(|(one, other)| one != other) {
                    links.push(Link {
                        one,
                        other,
                        percent: None,
                        same_text: false,
                        same_title: same_title(&names[one], &names[other]),
                        by_person: true,
                    });
                }
            }
        }
    }
    for pair in pairs {
        if let Some((one, other)) = both(pair.one, pair.other).filter(|(one, other)| one != other) {
            links.push(Link {
                one,
                other,
                percent: Some(pair.percent.min(100)),
                same_text: pair.same_text,
                same_title: same_title(&names[one], &names[other]),
                by_person: false,
            });
        }
    }
    links.sort_by_key(|link| {
        (
            Reverse(strength(link)),
            files[link.one].id.min(files[link.other].id),
            files[link.one].id.max(files[link.other].id),
        )
    });

    let mut home: Vec<usize> = (0..files.len()).collect();
    let mut clusters: Vec<Cluster> = names
        .iter()
        .enumerate()
        .map(|(at, name)| Cluster {
            members: vec![at],
            title: name.title.clone(),
            words: name.words.clone(),
            numbers: name.numbers.clone(),
        })
        .collect();
    for (step, link) in links.iter().enumerate() {
        if step.is_multiple_of(512) && cancelled() {
            return Err(Cancelled);
        }
        let (mut into, mut from) = (home[link.one], home[link.other]);
        if into == from {
            continue;
        }
        if clusters[into].members.len() < clusters[from].members.len() {
            std::mem::swap(&mut into, &mut from);
        }
        let kept_apart = clusters[from].members.iter().any(|member| {
            apart
                .get(member)
                .is_some_and(|others| others.iter().any(|other| home[*other] == into))
        });
        if kept_apart || !fits(link, &clusters[into], &clusters[from]) {
            continue;
        }
        let moved = std::mem::take(&mut clusters[from].members);
        for member in &moved {
            home[*member] = into;
        }
        clusters[into].members.extend(moved);
        if clusters[into].words.len() < clusters[from].words.len() {
            clusters[into].words = std::mem::take(&mut clusters[from].words);
            clusters[into].title = std::mem::take(&mut clusters[from].title);
        }
        if clusters[into].numbers.is_empty() {
            clusters[into].numbers = std::mem::take(&mut clusters[from].numbers);
        }
    }

    // The links are in order, so the first one inside the group is the strongest.
    let mut reasons: HashMap<usize, Reason> = HashMap::new();
    for link in &links {
        if home[link.one] != home[link.other] {
            continue;
        }
        for (file, with) in [(link.one, link.other), (link.other, link.one)] {
            reasons.entry(file).or_insert(Reason {
                with: files[with].id,
                percent: link.percent,
                same_text: link.same_text,
                same_title: link.same_title,
                by_person: link.by_person,
            });
        }
    }
    let mut groups: Vec<Group> = clusters
        .into_iter()
        .filter(|cluster| cluster.members.len() > 1)
        .map(|cluster| finish(cluster.members, files, &names, &reasons))
        .collect();
    groups.sort_by_key(|group| (Reverse(group.members.len()), group.members[0].file));
    Ok(groups)
}

fn strength(link: &Link) -> (bool, bool, bool, Option<u8>) {
    (
        link.by_person,
        link.same_text,
        link.same_title,
        link.percent,
    )
}

fn names(files: &[File<'_>]) -> Vec<Name> {
    let mut names: Vec<Name> = files.iter().map(|file| name::read(file.name)).collect();
    // "proposal 2" is a version when there is a "proposal" too. "Chapter 1" and "Chapter 2" are not.
    let plain: HashSet<(String, Vec<String>)> = names
        .iter()
        .filter(|name| name.trailing.is_none() && !name.title.is_empty())
        .map(|name| (name.title.clone(), name.numbers.clone()))
        .collect();
    for name in &mut names {
        if name.trailing.is_some() {
            let before = name.numbers[..name.numbers.len() - 1].to_vec();
            if plain.contains(&(name.title.clone(), before)) {
                name.trailing_is_version();
            }
        }
    }
    names
}

fn same_title(one: &Name, other: &Name) -> bool {
    !one.title.is_empty() && one.title == other.title && one.numbers == other.numbers
}

/// Whether two sets of files may be one document. Documents made from one form have most wording in common
/// but another name or number in the title, so they stay apart: "invoice-0412" and "invoice-0398", or
/// "contract Asha" and "contract Ravi".
fn fits(link: &Link, one: &Cluster, other: &Cluster) -> bool {
    if link.by_person || link.same_text {
        return true;
    }
    let numbers =
        one.numbers.is_empty() || other.numbers.is_empty() || one.numbers == other.numbers;
    let within = |small: &[String], large: &[String]| {
        small.iter().all(|word| large.binary_search(word).is_ok())
    };
    let words = one.title == other.title
        || within(&one.words, &other.words)
        || within(&other.words, &one.words);
    let enough = if link.same_title {
        SAME_TITLE
    } else {
        LONGER_TITLE
    };
    numbers && words && link.percent.is_some_and(|percent| percent >= enough)
}

fn finish(
    mut members: Vec<usize>,
    files: &[File<'_>],
    names: &[Name],
    reasons: &HashMap<usize, Reason>,
) -> Group {
    members.sort_by_key(|&at| {
        let number = names[at].number();
        (
            number.is_none(),
            number,
            files[at].modified_ms.unwrap_or(i64::MAX),
            files[at].id,
        )
    });
    Group {
        notes: notes(&members, files, names),
        members: members
            .into_iter()
            .filter_map(|at| {
                Some(Member {
                    file: files[at].id,
                    marks: names[at].marks.clone(),
                    reason: *reasons.get(&at)?,
                })
            })
            .collect(),
    }
}

fn notes(members: &[usize], files: &[File<'_>], names: &[Name]) -> Vec<Note> {
    let mut notes = Vec::new();
    let dated = || {
        members
            .iter()
            .filter_map(|&at| Some((files[at].modified_ms?, at)))
    };

    let numbered = || dated().filter_map(|(date, at)| Some((names[at].number()?, date, at)));
    if let (Some(highest), Some(newest)) = (
        numbered().max_by_key(|&(number, date, _)| (number, date)),
        numbered().max_by_key(|&(number, date, _)| (date, number)),
    ) && highest.0 > newest.0
        && highest.1 < newest.1
    {
        notes.push(Note::NumberAndDateDisagree {
            highest: files[highest.2].id,
            newest: files[newest.2].id,
        });
    }

    let is = |at: usize, stages: &[Stage]| {
        names[at]
            .marks
            .iter()
            .any(|mark| matches!(mark, Mark::Stage(stage) if stages.contains(stage)))
    };
    let last = dated()
        .filter(|&(_, at)| is(at, &[Stage::Final, Stage::Signed]))
        .max();
    if let (Some(last), Some(newer)) = (last, dated().max())
        && newer.0 > last.0
    {
        notes.push(Note::ChangedAfterFinal {
            last: files[last.1].id,
            newer: files[newer.1].id,
        });
    }
    if members
        .iter()
        .filter(|&&at| is(at, &[Stage::Final]))
        .count()
        > 1
    {
        notes.push(Note::SeveralFinal);
    }
    notes
}
