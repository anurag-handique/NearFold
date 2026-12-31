//! Links between documents, by what they have in common.

use crate::timeline::{Fixes, Placed};
use crate::{DateCorrection, Facts, Kind, Meaning, Named, Source};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the person said about a name.
#[derive(Clone, PartialEq, Eq)]
pub enum Correction {
    /// In this file it is not that person, organisation or topic.
    NotInFile { file: i64, kind: Kind, key: String },
    /// It is none at all, in any file.
    Never { kind: Kind, key: String },
    /// Two ways to write the same one. The files of `key` are listed under `as_key`.
    SameAs {
        kind: Kind,
        key: String,
        as_key: String,
    },
}

/// Leaves the names out.
impl std::fmt::Debug for Correction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotInFile { .. } => "NotInFile",
            Self::Never { .. } => "Never",
            Self::SameAs { .. } => "SameAs",
        })
    }
}

/// Files that belong together for a known reason, such as a collection or a group of versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: i64,
    pub files: Vec<i64>,
}

/// A person, organisation or topic with all its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity<'a> {
    pub kind: Kind,
    pub key: String,
    /// In the order of the file numbers, each with its places.
    pub files: Vec<(i64, &'a Named)>,
}

impl Entity<'_> {
    /// As it is written in most files.
    pub fn name(&self) -> &str {
        let mut names: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, named) in &self.files {
            *names.entry(&named.name).or_default() += 1;
        }
        names
            .into_iter()
            .max_by_key(|&(name, count)| (count, std::cmp::Reverse(name)))
            .map_or("", |(name, _)| name)
    }

    /// At least one file is sure.
    pub fn sure(&self) -> bool {
        self.files.iter().any(|(_, named)| named.sure)
    }
}

/// Something that two files have in common, with a place in each.
#[derive(Clone, PartialEq, Eq)]
pub struct Shared {
    pub kind: Kind,
    pub key: String,
    pub here: Source,
    pub there: Source,
    /// Sure in both files.
    pub sure: bool,
}

/// Leaves the name out.
impl std::fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Shared({:?})", self.kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub file: i64,
    /// The rarest first, because a name that is in every file says little.
    pub because: Vec<Shared>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Node {
    File(i64),
    Name {
        kind: Kind,
        key: String,
    },
    /// The date with this [`crate::FoundDate::key`].
    Date {
        file: i64,
        key: i64,
    },
    Group(i64),
}

/// Leaves the name out.
impl std::fmt::Debug for Node {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(id) => write!(formatter, "File({id})"),
            Self::Name { kind, .. } => write!(formatter, "Name({kind:?})"),
            Self::Date { file, .. } => write!(formatter, "Date(in {file})"),
            Self::Group(id) => write!(formatter, "Group({id})"),
        }
    }
}

/// Why two nodes are connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    /// The file says it at this place.
    Text { source: Source, sure: bool },
    /// The file is in the group.
    InGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// Places in [`Graph::nodes`].
    pub one: usize,
    pub other: usize,
    pub because: Because,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Graph {
    /// The start is the first one, and nearer ones come before farther ones.
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Some connected nodes were left out, because there are more than asked for.
    pub cut: bool,
}

/// A topic in more than one in this many files is only the usual wording of this library.
const USUAL: usize = 4;
/// With fewer files, that share means nothing.
const SMALL: usize = 8;
/// A name in more files than this does not relate them. It is still listed with all its files.
const TOO_MANY: usize = 1_000;

type NameKey<'a> = (Kind, &'a str);

/// The facts of all documents, joined by name.
pub struct Library<'a> {
    entities: Vec<Entity<'a>>,
    by_name: HashMap<(Kind, String), usize>,
    /// The entities of each file, with the place of the file in each.
    by_file: HashMap<i64, Vec<(usize, usize)>>,
    /// Dates with a known meaning, without dates of birth.
    dates: HashMap<i64, Vec<(i64, Source)>>,
    groups: &'a [Group],
    groups_of: HashMap<i64, Vec<usize>>,
}

impl<'a> Library<'a> {
    pub fn new(
        facts: impl IntoIterator<Item = &'a Facts>,
        corrections: &'a [Correction],
        dates: &[DateCorrection],
        groups: &'a [Group],
    ) -> Self {
        let mut not_in: HashSet<(i64, NameKey<'_>)> = HashSet::new();
        let mut never: HashSet<NameKey<'_>> = HashSet::new();
        let mut same: HashMap<NameKey<'_>, &str> = HashMap::new();
        for correction in corrections {
            match correction {
                Correction::NotInFile { file, kind, key } => {
                    not_in.insert((*file, (*kind, key)));
                }
                Correction::Never { kind, key } => {
                    never.insert((*kind, key));
                }
                Correction::SameAs { kind, key, as_key } => {
                    same.insert((*kind, key), as_key);
                }
            }
        }

        let fixes = Fixes::new(dates);
        let mut joined: BTreeMap<(Kind, String), Vec<(i64, &'a Named)>> = BTreeMap::new();
        let mut known_dates: HashMap<i64, Vec<(i64, Source)>> = HashMap::new();
        let mut files = 0;
        for facts in facts {
            files += 1;
            for named in &facts.names {
                let mut key = named.key.as_str();
                let mut out = false;
                // As many steps as there are corrections, in case they go round in a circle.
                for _ in 0..=same.len() {
                    let name = (named.kind, key);
                    out |= never.contains(&name) || not_in.contains(&(facts.file, name));
                    match same.get(&name) {
                        Some(next) if !out => key = next,
                        _ => break,
                    }
                }
                if out {
                    continue;
                }
                let list = joined.entry((named.kind, key.to_owned())).or_default();
                // Two spellings in one file are one file.
                if list.last().is_none_or(|(file, _)| *file != facts.file) {
                    list.push((facts.file, named));
                }
            }
            let dates = facts.dates.iter().filter(|found| {
                found
                    .meaning
                    .is_some_and(|meaning| meaning != Meaning::Birth)
                    && !matches!(fixes.placed(found), Placed::NotADate)
            });
            known_dates
                .entry(facts.file)
                .or_default()
                .extend(dates.map(|found| (found.key, found.source)));
        }

        let mut library = Self {
            entities: Vec::new(),
            by_name: HashMap::new(),
            by_file: known_dates.keys().map(|file| (*file, Vec::new())).collect(),
            dates: known_dates,
            groups,
            groups_of: HashMap::new(),
        };
        for ((kind, key), mut list) in joined {
            list.sort_by_key(|(file, _)| *file);
            let usual = files >= SMALL && list.len() * USUAL > files;
            if kind == Kind::Topic && (list.len() < 2 || usual) {
                continue;
            }
            let at = library.entities.len();
            for (place, (file, _)) in list.iter().enumerate() {
                library.by_file.entry(*file).or_default().push((at, place));
            }
            library.by_name.insert((kind, key.clone()), at);
            library.entities.push(Entity {
                kind,
                key,
                files: list,
            });
        }
        // The rarest first, but those that connect nothing at the end.
        let entities = &library.entities;
        for list in library.by_file.values_mut() {
            list.sort_by_key(|&(at, _)| {
                let count = entities[at].files.len();
                (count == 1, entities[at].kind == Kind::Topic, count, at)
            });
        }
        for (at, group) in groups.iter().enumerate() {
            for file in &group.files {
                library.groups_of.entry(*file).or_default().push(at);
            }
        }
        library
    }

    /// Everyone or everything of one kind, those in most files first.
    pub fn entities(&self, kind: Kind) -> Vec<&Entity<'a>> {
        let mut list: Vec<&Entity<'a>> = self
            .entities
            .iter()
            .filter(|entity| entity.kind == kind)
            .collect();
        list.sort_by(|one, other| {
            (other.files.len().cmp(&one.files.len())).then_with(|| one.key.cmp(&other.key))
        });
        list
    }

    /// The key as it is after [`Correction::SameAs`].
    pub fn entity(&self, kind: Kind, key: &str) -> Option<&Entity<'a>> {
        let at = *self.by_name.get(&(kind, key.to_owned()))?;
        self.entities.get(at)
    }

    /// Files with something in common with this one, those with the most and rarest first.
    pub fn related(&self, file: i64, most: usize) -> Vec<Related> {
        let mut found: HashMap<i64, (f64, Vec<Shared>)> = HashMap::new();
        for &(at, place) in self.by_file.get(&file).into_iter().flatten() {
            let entity = &self.entities[at];
            let count = entity.files.len();
            if !(2..=TOO_MANY).contains(&count) {
                continue;
            }
            let here = entity.files[place].1;
            // A name in two files says more than one in a hundred. Topics are rough, so they count half.
            let weight = if entity.kind == Kind::Topic { 0.5 } else { 1.0 } / (count - 1) as f64;
            for (other, there) in &entity.files {
                if *other == file {
                    continue;
                }
                let (score, because) = found.entry(*other).or_default();
                *score += weight;
                because.push(Shared {
                    kind: entity.kind,
                    key: entity.key.clone(),
                    here: here.sources[0],
                    there: there.sources[0],
                    sure: here.sure && there.sure,
                });
            }
        }
        let mut list: Vec<(f64, Related)> = found
            .into_iter()
            .map(|(file, (score, because))| (score, Related { file, because }))
            .collect();
        list.sort_by(|(one, a), (other, b)| other.total_cmp(one).then(a.file.cmp(&b.file)));
        list.truncate(most);
        list.into_iter().map(|(_, related)| related).collect()
    }

    /// What is connected to `start` in up to `steps` steps, `most` nodes at most. Empty if it is not known.
    pub fn graph(&self, start: Node, steps: usize, most: usize) -> Graph {
        let mut graph = Graph::default();
        if most == 0 || !self.knows(&start) {
            return graph;
        }
        let mut places: HashMap<Node, (usize, usize)> = HashMap::from([(start.clone(), (0, 0))]);
        graph.nodes.push(start);
        let mut at = 0;
        while at < graph.nodes.len() {
            let node = graph.nodes[at].clone();
            let step = places[&node].1;
            self.each_neighbour(&node, |next, because| {
                let place = match places.get(&next) {
                    // Its connections were already added from the other side.
                    Some(&(place, _)) if place < at => return,
                    Some(&(place, _)) => place,
                    None if step >= steps => return,
                    None if graph.nodes.len() >= most => {
                        graph.cut = true;
                        // The nodes that are there can still be connected to each other.
                        return;
                    }
                    None => {
                        places.insert(next.clone(), (graph.nodes.len(), step + 1));
                        graph.nodes.push(next);
                        graph.nodes.len() - 1
                    }
                };
                graph.edges.push(Edge {
                    one: at,
                    other: place,
                    because,
                });
            });
            at += 1;
        }
        graph
    }

    fn knows(&self, node: &Node) -> bool {
        match node {
            Node::File(file) => {
                self.by_file.contains_key(file) || self.groups_of.contains_key(file)
            }
            Node::Name { kind, key } => self.entity(*kind, key).is_some(),
            Node::Date { file, key } => self.date(*file, *key).is_some(),
            Node::Group(id) => self.groups.iter().any(|group| group.id == *id),
        }
    }

    fn date(&self, file: i64, key: i64) -> Option<Source> {
        self.dates
            .get(&file)?
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, source)| *source)
    }

    fn each_neighbour(&self, node: &Node, mut next: impl FnMut(Node, Because)) {
        let text = |named: &Named| Because::Text {
            source: named.sources[0],
            sure: named.sure,
        };
        match node {
            Node::File(file) => {
                for group in self.groups_of.get(file).into_iter().flatten() {
                    next(Node::Group(self.groups[*group].id), Because::InGroup);
                }
                for &(at, place) in self.by_file.get(file).into_iter().flatten() {
                    let entity = &self.entities[at];
                    let name = Node::Name {
                        kind: entity.kind,
                        key: entity.key.clone(),
                    };
                    next(name, text(entity.files[place].1));
                }
                for (key, source) in self.dates.get(file).into_iter().flatten() {
                    let date = Node::Date {
                        file: *file,
                        key: *key,
                    };
                    // What a date means is always a guess.
                    let because = Because::Text {
                        source: *source,
                        sure: false,
                    };
                    next(date, because);
                }
            }
            Node::Name { kind, key } => {
                for (file, named) in self.entity(*kind, key).into_iter().flat_map(|e| &e.files) {
                    next(Node::File(*file), text(named));
                }
            }
            Node::Date { file, key } => {
                if let Some(source) = self.date(*file, *key) {
                    let because = Because::Text {
                        source,
                        sure: false,
                    };
                    next(Node::File(*file), because);
                }
            }
            Node::Group(id) => {
                for group in self.groups.iter().filter(|group| group.id == *id) {
                    for file in &group.files {
                        next(Node::File(*file), Because::InGroup);
                    }
                }
            }
        }
    }
}
