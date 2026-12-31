//! Folders for the loose files of one folder, from a request in plain words (ORG-05).
//!
//! The model turns the request into a few rules: which kinds of file go into which folder. It is told only
//! the request and how many files there are of each kind, so no name and no document text can influence it.
//! The files are then placed by those rules here.

use crate::file::{Confidence, Suggestion};
use crate::kinds::{Category, Kind};
use crate::names::{NameProblem, is_folder_name};
use crate::words::{same, words};
use crate::{Problem, parse, question};
use nearfold_model_runner::{Answer, Question};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt;

/// The longest request, in bytes.
pub const MAX_REQUEST_BYTES: usize = 1024;
const MAX_FOLDERS: usize = 12;

const INSTRUCTIONS: &str = "You plan folders for the loose files of one folder. Nothing is moved by your \
answer: a person looks at it first. The user message is JSON with the person's request, and with how many \
files there are in each group. Answer with JSON:\n\
- folders: each with a short name in the language of the request, the groups whose files go into it, and \
words. Use words only when the request names a topic: then list those words exactly as in the request, and \
files with one of them in their name go there. Use a group in one folder only. Leave out what the request \
does not cover. A name is never a path.\n\
- dates: \"year\" or \"month\" if the request asks to sort by date, otherwise \"none\".\n\
- date_first: true if the years or months are the outer folders, false if they are inside the others.\n\
If the request only asks for years or months, leave folders empty. If it asks for something else than \
sorting files into folders, leave folders empty and set dates to \"none\".";

/// Why a file must not be touched now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blocked {
    InUse,
    /// Its contents are not on this computer.
    CloudOnly,
}

/// A file that lies directly in the folder. `Debug` leaves the name out.
#[derive(Clone, Copy)]
pub struct Loose<'a> {
    pub id: i64,
    pub name: &'a str,
    /// What [`read_file_answer`](crate::read_file_answer) said, if it was asked. One with low confidence is
    /// not used.
    pub suggestion: Option<&'a Suggestion>,
    /// Year and month of the last change, in local time.
    pub modified: Option<(u16, u8)>,
    pub blocked: Option<Blocked>,
}

/// What put a file into its folder.
#[derive(Clone, PartialEq, Eq)]
pub enum Matched {
    /// This word of the request is in its name or tags.
    Word(String),
    Category(Category),
    Kind(Kind),
    /// Only its date.
    Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateFrom {
    /// The date stands in the document.
    Text,
    /// The date of the last change, which can be the day of a download.
    LastChange,
}

/// Where one file would go. `Debug` leaves the words out.
#[derive(Clone, PartialEq, Eq)]
pub struct Move {
    pub file: i64,
    /// The number of its folder in [`Proposal::folders`].
    pub folder: usize,
    pub matched: Matched,
    /// Set if the file is in a folder for a year or month.
    pub date: Option<DateFrom>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhyLeft {
    InUse,
    CloudOnly,
    /// A program, an installer, code or an unknown type. Other files may depend on its place.
    KeepsPlace,
    NoClearPlace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Left {
    pub file: i64,
    pub why: WhyLeft,
}

/// A folder of the proposal. `Debug` leaves the name out.
#[derive(Clone, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    /// The number of the folder around it, always a smaller one. `None` for one directly in the sorted folder.
    pub parent: Option<usize>,
    /// It is there already. Known only for folders directly in the sorted folder.
    pub exists: bool,
}

/// A proposed structure. Nothing has changed. `Debug` shows only how much there is.
#[derive(Clone, PartialEq, Eq)]
pub struct Proposal {
    folders: Vec<Folder>,
    moves: Vec<Move>,
    left: Vec<Left>,
    existing: Vec<String>,
}

impl Proposal {
    /// Only folders that would get a file, or that hold one that does.
    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// In the order of the given files.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// The files that stay where they are, in the order they were given.
    pub fn left(&self) -> &[Left] {
        &self.left
    }

    /// The names from the sorted folder down to this one. Join them with the separator of the system, and give
    /// the result to the planner like any other target. Panics if there is no folder with this number.
    pub fn path(&self, folder: usize) -> Vec<&str> {
        let mut path = Vec::new();
        let mut at = Some(folder);
        while let Some(number) = at {
            path.push(self.folders[number].name.as_str());
            at = self.folders[number].parent;
        }
        path.reverse();
        path
    }

    /// How many files would be in this folder, with the folders inside it.
    pub fn files_in(&self, folder: usize) -> usize {
        self.moves
            .iter()
            .filter(|one| {
                let mut at = Some(one.folder);
                while at.is_some_and(|number| number != folder) {
                    at = at.and_then(|number| self.folders[number].parent);
                }
                at.is_some()
            })
            .count()
    }

    /// Gives a folder the name that the person typed. Panics if there is no folder with this number.
    pub fn rename(&mut self, folder: usize, name: &str) -> Result<(), NameProblem> {
        let name = name.trim();
        if !is_folder_name(name) {
            return Err(NameProblem::NotAllowed);
        }
        let parent = self.folders[folder].parent;
        if self.position(parent, name).is_some_and(|at| at != folder) {
            return Err(NameProblem::Taken);
        }
        self.folders[folder] = self.folder(parent, name);
        Ok(())
    }

    fn position(&self, parent: Option<usize>, name: &str) -> Option<usize> {
        let key = name.to_lowercase();
        self.folders
            .iter()
            .position(|one| one.parent == parent && one.name.to_lowercase() == key)
    }

    /// Takes the spelling of a folder that is there already.
    fn folder(&self, parent: Option<usize>, name: &str) -> Folder {
        let key = name.to_lowercase();
        let there = self
            .existing
            .iter()
            .find(|one| parent.is_none() && one.to_lowercase() == key);
        Folder {
            name: there.map_or(name, String::as_str).to_owned(),
            parent,
            exists: there.is_some(),
        }
    }

    /// The number of the folder at this place. It is added if it is not there.
    fn reach(&mut self, path: &[&str]) -> Option<usize> {
        let mut parent = None;
        for name in path {
            let at = self.position(parent, name).unwrap_or_else(|| {
                self.folders.push(self.folder(parent, name));
                self.folders.len() - 1
            });
            parent = Some(at);
        }
        parent
    }
}

impl fmt::Debug for Loose<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Loose({})", self.id)
    }
}

impl fmt::Debug for Matched {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Word(_) => formatter.write_str("Word"),
            Self::Category(category) => write!(formatter, "Category({category:?})"),
            Self::Kind(kind) => write!(formatter, "Kind({kind:?})"),
            Self::Date => formatter.write_str("Date"),
        }
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Move({} to {}, {:?})",
            self.file, self.folder, self.matched
        )
    }
}

impl fmt::Debug for Folder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Folder(in {:?})", self.parent)
    }
}

impl fmt::Debug for Proposal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Proposal")
            .field("folders", &self.folders.len())
            .field("moves", &self.moves.len())
            .field("left", &self.left.len())
            .finish()
    }
}

/// What to ask the model for this request. It is told how many files there are, not what they are called.
pub fn folder_question(request: &str, files: &[Loose<'_>]) -> Result<Question, Problem> {
    check_request(request)?;
    let mut groups: BTreeMap<&str, u32> = BTreeMap::new();
    for file in files {
        if why_left(file).is_none() {
            let category = category(file).map(Category::code);
            let kind = Kind::of(file.name).map(Kind::code);
            // A document whose category is known counts there, so that the numbers add up.
            if let Some(group) = category.or(kind) {
                *groups.entry(group).or_default() += 1;
            }
        }
    }
    if groups.is_empty() {
        return Err(Problem::NothingToPropose);
    }
    // Also the kinds of files that have a category: "documents" can still take them.
    let mut allowed: Vec<&str> = groups.keys().copied().collect();
    for kind in files.iter().filter_map(|file| Kind::of(file.name)) {
        if !allowed.contains(&kind.code()) {
            allowed.push(kind.code());
        }
    }
    let schema = json!({
        "type": "object",
        "properties": {
            "folders": {
                "type": "array",
                "maxItems": MAX_FOLDERS,
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "maxLength": 40 },
                        "groups": {
                            "type": "array",
                            "items": { "type": "string", "enum": allowed },
                            "maxItems": 8,
                        },
                        "words": {
                            "type": "array",
                            "items": { "type": "string", "maxLength": 30 },
                            "maxItems": 4,
                        },
                    },
                    "required": ["name", "groups", "words"],
                    "additionalProperties": false,
                },
            },
            "dates": { "type": "string", "enum": ["none", "year", "month"] },
            "date_first": { "type": "boolean" },
        },
        "required": ["folders", "dates", "date_first"],
        "additionalProperties": false,
    });
    let data = json!({ "request": request.trim(), "groups": groups });
    Ok(question(INSTRUCTIONS, &data, schema, 700))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    folders: Vec<ReplyFolder>,
    dates: Dates,
    date_first: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplyFolder {
    name: String,
    groups: Vec<String>,
    words: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Dates {
    None,
    Year,
    Month,
}

struct Rule {
    name: String,
    categories: Vec<Category>,
    kinds: Vec<Kind>,
    words: Vec<String>,
}

/// Places the files by the rules in the model's answer. `existing` are the names of the folders that are
/// already in the sorted folder.
pub fn read_folder_answer(
    request: &str,
    files: &[Loose<'_>],
    existing: &[&str],
    answer: &Answer,
) -> Result<Proposal, Problem> {
    check_request(request)?;
    let reply: Reply = parse(answer)?;
    if reply.folders.len() > MAX_FOLDERS {
        return Err(Problem::BadAnswer);
    }
    let rules = reply
        .folders
        .into_iter()
        .map(|folder| rule(folder, request))
        .collect::<Result<Vec<Rule>, Problem>>()?;

    let mut proposal = Proposal {
        folders: Vec::new(),
        moves: Vec::new(),
        left: Vec::new(),
        existing: existing.iter().map(|&name| name.to_owned()).collect(),
    };
    for file in files {
        let placed = match why_left(file) {
            Some(why) => Err(why),
            None => place(file, &rules, reply.dates, reply.date_first)
                .and_then(|(path, matched, date)| {
                    let path: Vec<&str> = path.iter().map(String::as_str).collect();
                    let folder = proposal.reach(&path)?;
                    Some(Move {
                        file: file.id,
                        folder,
                        matched,
                        date,
                    })
                })
                .ok_or(WhyLeft::NoClearPlace),
        };
        match placed {
            Ok(one) => proposal.moves.push(one),
            Err(why) => proposal.left.push(Left { file: file.id, why }),
        }
    }
    if proposal.moves.is_empty() {
        return Err(Problem::NothingToPropose);
    }
    Ok(proposal)
}

fn check_request(request: &str) -> Result<(), Problem> {
    if request.len() > MAX_REQUEST_BYTES {
        return Err(Problem::TooLong);
    }
    if words(request).is_empty() {
        return Err(Problem::NoText);
    }
    Ok(())
}

fn rule(folder: ReplyFolder, request: &str) -> Result<Rule, Problem> {
    let name = folder.name.trim();
    if !is_folder_name(name) {
        return Err(Problem::BadAnswer);
    }
    let mut rule = Rule {
        name: name.to_owned(),
        categories: Vec::new(),
        kinds: Vec::new(),
        words: Vec::new(),
    };
    for group in &folder.groups {
        if let Some(category) = Category::from_code(group) {
            rule.categories.push(category);
        } else {
            rule.kinds
                .push(Kind::from_code(group).ok_or(Problem::BadAnswer)?);
        }
    }
    // Only words that the person used. Very short ones, such as "my", would match by accident.
    let asked = words(request);
    for word in folder.words.iter().flat_map(|one| words(one)) {
        if word.key.chars().count() > 2 && asked.iter().any(|one| one.key == word.key) {
            rule.words.push(word.key);
        }
    }
    Ok(rule)
}

fn why_left(file: &Loose<'_>) -> Option<WhyLeft> {
    match file.blocked {
        Some(Blocked::InUse) => Some(WhyLeft::InUse),
        Some(Blocked::CloudOnly) => Some(WhyLeft::CloudOnly),
        None if Kind::of(file.name).is_none() => Some(WhyLeft::KeepsPlace),
        None => None,
    }
}

fn trusted<'a>(file: &Loose<'a>) -> Option<&'a Suggestion> {
    file.suggestion
        .filter(|one| one.confidence > Confidence::Low)
}

fn category(file: &Loose<'_>) -> Option<Category> {
    trusted(file).and_then(|one| one.category)
}

/// The names of the folders for a file, and why.
fn place(
    file: &Loose<'_>,
    rules: &[Rule],
    dates: Dates,
    date_first: bool,
) -> Option<(Vec<String>, Matched, Option<DateFrom>)> {
    let found = find_rule(file, rules);
    let date = date_folder(file, dates);
    let (rule, matched) = match found {
        Some(found) => found,
        // "Sort by year" needs no other folders.
        None if rules.is_empty() => {
            let (name, from) = date?;
            return Some((vec![name], Matched::Date, Some(from)));
        }
        None => return None,
    };
    let name = rule.name.clone();
    Some(match date {
        Some((date, from)) if date_first => (vec![date, name], matched, Some(from)),
        Some((date, from)) => (vec![name, date], matched, Some(from)),
        None if date_first && dates != Dates::None => return None,
        None => (vec![name], matched, None),
    })
}

/// The closest rule wins, whatever the order: a word of the request, then the category, then the kind.
fn find_rule<'a>(file: &Loose<'_>, rules: &'a [Rule]) -> Option<(&'a Rule, Matched)> {
    let mut own: Vec<String> = words(file.name).into_iter().map(|word| word.key).collect();
    if let Some(suggestion) = trusted(file) {
        own.extend(
            suggestion
                .tags
                .iter()
                .flat_map(|tag| words(tag))
                .map(|word| word.key),
        );
    }
    let by_word = rules.iter().find_map(|rule| {
        let word = rule
            .words
            .iter()
            .find(|word| own.iter().any(|one| same(one, word)))?;
        Some((rule, Matched::Word(word.clone())))
    });
    let by_category = || {
        let category = category(file)?;
        let rule = rules
            .iter()
            .find(|rule| rule.categories.contains(&category))?;
        Some((rule, Matched::Category(category)))
    };
    let by_kind = || {
        let kind = Kind::of(file.name)?;
        let rule = rules.iter().find(|rule| rule.kinds.contains(&kind))?;
        Some((rule, Matched::Kind(kind)))
    };
    by_word.or_else(by_category).or_else(by_kind)
}

/// The date in the document comes first. A document that gives only its year gets no folder for a month,
/// because the month of the last change may belong to another year.
fn date_folder(file: &Loose<'_>, dates: Dates) -> Option<(String, DateFrom)> {
    let (year, month, from) = match trusted(file).and_then(|one| one.date) {
        Some(date) => (date.year, date.month, DateFrom::Text),
        None => {
            let (year, month) = file.modified?;
            (year, Some(month), DateFrom::LastChange)
        }
    };
    // Broken clocks and archives give files dates such as 1601.
    if !(1970..=2199).contains(&year) && from == DateFrom::LastChange {
        return None;
    }
    match dates {
        Dates::None => None,
        Dates::Year => Some((format!("{year:04}"), from)),
        Dates::Month => {
            let month = month.filter(|month| (1..=12).contains(month))?;
            Some((format!("{year:04}-{month:02}"), from))
        }
    }
}
