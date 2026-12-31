//! The person's file rules (ORG-06). `nearfold_rules` decides what a rule says about a file. Here the index
//! and the disk answer its questions, and what comes out is a plan like the one of the organiser: nothing
//! moves before the person approves it there, and it can be undone in the same way.

use crate::error::{Error, ErrorCode, Result};
use crate::organise::{self, Draft, Move};
use crate::platform;
use crate::recent::one_file;
use crate::settings;
use crate::types::{
    FileRule, FileRules, ModelRule, Plan, PlanItem, RuleAction, RuleChoices, RuleFolder, RuleMatch,
    RulePlace, RulePreview, RuleReason, RuleRoot, RuleSuggestions, SortBy, ToldFile,
};
use nearfold_rules::{
    Action, Blocked, Condition, Doubt, Facts, File, Folder, Happened, NotTurnedOn, Preview,
    Problem, Proposed, Root, Rule, RuleSet, When,
};
use rusqlite::{Connection, OptionalExtension, Params, Transaction, TransactionBehavior};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Not a setting: the rules, as `RuleSet` writes them.
const SAVED: &str = "rules.saved";
const FOLDERS: i64 = 500;
const MODEL_FOLDERS: i64 = 40;

const FILE: &str = "SELECT f.id, d.root_id, d.rel_path, f.name, f.size, f.os_attributes,
        strftime('%Y %m %d', f.modified_ns / 1000000000, 'unixepoch', 'localtime')";
const LISTED: &str = "f.missing_ns IS NULL AND f.name_raw IS NULL AND d.rel_raw IS NULL";

fn load(connection: &Connection) -> Result<(RuleSet, usize)> {
    Ok(match settings::read(connection, SAVED)? {
        // Nothing is thrown away as long as nothing is saved.
        Some(text) => RuleSet::load(&text).unwrap_or((RuleSet::default(), 1)),
        None => (RuleSet::default(), 0),
    })
}

/// Also notes which folders have rules that are on, so that new files are noticed there and nowhere else.
fn save(connection: &Connection, set: &RuleSet) -> Result<()> {
    settings::write(connection, SAVED, &set.save())?;
    connection.execute("DELETE FROM rule_roots", [])?;
    for entry in set.entries().iter().filter(|entry| entry.is_on()) {
        connection.execute(
            "INSERT OR IGNORE INTO rule_roots SELECT id FROM scan_roots WHERE id = ?1",
            [entry.rule().folder.root],
        )?;
    }
    connection.execute(
        "DELETE FROM rule_news WHERE file_id NOT IN
             (SELECT f.id FROM files f JOIN directories d ON d.id = f.dir_id
              JOIN rule_roots r ON r.root_id = d.root_id)",
        [],
    )?;
    Ok(())
}

/// Changes the rules, all of it or nothing.
fn change<T>(
    connection: &Connection,
    action: impl FnOnce(&mut RuleSet, &[Root]) -> Result<T>,
) -> Result<T> {
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let (mut set, _) = load(&transaction)?;
    let result = action(&mut set, &roots(&transaction)?)?;
    save(&transaction, &set)?;
    transaction.commit()?;
    Ok(result)
}

/// The rules from a damaged index, all switched off: the files they were tried on are not known any more.
pub fn restore(connection: &Connection, key: &str, value: &str) -> Result<()> {
    if key == SAVED
        && let Some((mut set, _)) = RuleSet::load(value)
    {
        let all: Vec<i64> = set.entries().iter().map(|entry| entry.id()).collect();
        for id in all {
            set.turn_off(id);
        }
        save(connection, &set)?;
    }
    Ok(())
}

fn roots(connection: &Connection) -> Result<Vec<Root>> {
    Ok(connection
        .prepare_cached("SELECT id, path, volume_id FROM scan_roots ORDER BY id")?
        .query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                name: row.get(1)?,
                volume: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn list(connection: &Connection) -> Result<FileRules> {
    let (set, lost) = load(connection)?;
    let roots = roots(connection)?;
    let mut rules = Vec::new();
    for entry in set.entries() {
        let circle = set.circle(entry.id());
        rules.push(FileRule {
            id: entry.id(),
            on: entry.is_on(),
            text: nearfold_rules::describe(entry.rule(), &roots),
            choices: choices(connection, entry.rule())?,
            problems: nearfold_rules::check(entry.rule(), &roots)
                .into_iter()
                .map(|problem| explain(problem).to_owned())
                .collect(),
            circle: set
                .entries()
                .iter()
                .filter(|other| circle.contains(&other.id()))
                .map(|other| other.rule().name.clone())
                .collect(),
        });
    }
    let watched = connection
        .prepare_cached(
            "SELECT r.id, r.path FROM rule_roots w JOIN scan_roots r ON r.id = w.root_id
             ORDER BY r.path COLLATE NOCASE",
        )?
        .query_map([], |row| {
            Ok(RuleRoot {
                id: row.get(0)?,
                display_path: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(FileRules {
        rules,
        lost,
        roots: watched,
    })
}

/// Folders that a rule can look in: the approved ones, and those below them with the most files.
pub fn folders(connection: &Connection) -> Result<Vec<RuleFolder>> {
    let mut select = connection.prepare_cached(
        "SELECT id, path, rel_path FROM (
             SELECT d.id, r.path, d.rel_path FROM directories d JOIN scan_roots r ON r.id = d.root_id
             WHERE d.rel_raw IS NULL AND r.status <> 'unavailable'
             ORDER BY d.rel_path <> '',
                 (SELECT count(*) FROM files f WHERE f.dir_id = d.id AND f.missing_ns IS NULL) DESC
             LIMIT ?1)
         ORDER BY path COLLATE NOCASE, rel_path COLLATE NOCASE",
    )?;
    let rows = select.query_map([FOLDERS], |row| {
        Ok(RuleFolder {
            id: row.get(0)?,
            display_path: platform::display_folder(
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
            ),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The approved folders and those with the most files, for a model.
pub fn places(connection: &Connection) -> Result<Vec<RulePlace>> {
    let mut select = connection.prepare_cached(
        "SELECT r.id, r.path, d.rel_path FROM directories d JOIN scan_roots r ON r.id = d.root_id
         WHERE d.rel_raw IS NULL AND r.status <> 'unavailable'
         ORDER BY d.rel_path <> '',
             (SELECT count(*) FROM files f WHERE f.dir_id = d.id AND f.missing_ns IS NULL) DESC
         LIMIT ?1",
    )?;
    let rows = select.query_map([MODEL_FOLDERS], |row| {
        Ok(RulePlace {
            root: row.get(0)?,
            name: row.get(1)?,
            path: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn from_model(
    connection: &Connection,
    request: &str,
    answer: &str,
) -> Result<Option<ModelRule>> {
    let roots = roots(connection)?;
    let Ok(rule) = nearfold_rules::read_model_rule(answer, &roots) else {
        return Ok(None);
    };
    let doubts = nearfold_rules::doubts(request, &rule, &roots)
        .into_iter()
        .map(|doubt| match doubt {
            Doubt::NotMentioned(what) => format!("You did not mention “{what}”."),
            Doubt::Exception(word) => format!("A rule cannot follow “{word}”."),
            Doubt::CannotDo(word) => format!("No rule can do this: “{word}”."),
            Doubt::Schedule(word) => {
                format!("Rules look at new files, not at a time such as “{word}”.")
            }
        })
        .collect();
    Ok(Some(ModelRule {
        choices: choices(connection, &rule)?,
        text: nearfold_rules::describe(&rule, &roots),
        doubts,
    }))
}

/// The rule that the person filled in, not checked yet.
fn rule(connection: &Connection, choices: &RuleChoices) -> Result<Rule> {
    let folder = connection
        .prepare_cached(
            "SELECT root_id, rel_path FROM directories WHERE id = ?1 AND rel_raw IS NULL",
        )?
        .query_row([choices.folder], |row| {
            Ok(Folder {
                root: row.get(0)?,
                path: row.get(1)?,
            })
        })
        .optional()?
        .ok_or_else(|| Error::invalid("Choose the folder that the rule looks in."))?;
    let words = |words: &[String]| -> Vec<String> {
        words
            .iter()
            .map(|word| word.trim().to_owned())
            .filter(|word| !word.is_empty())
            .collect()
    };
    let types: Vec<String> = words(&choices.types)
        .iter()
        .map(|one| one.trim_start_matches('.').to_lowercase())
        .collect();
    let mut conditions = Vec::new();
    for (list, condition) in [
        (types, Condition::Type as fn(Vec<String>) -> Condition),
        (words(&choices.name_words), Condition::NameContains),
        (words(&choices.text_words), Condition::TextContains),
    ] {
        if !list.is_empty() {
            conditions.push(condition(list));
        }
    }
    conditions.extend(choices.larger_than.map(Condition::LargerThan));
    conditions.extend(choices.smaller_than.map(Condition::SmallerThan));
    Ok(Rule {
        name: choices.name.trim().to_owned(),
        when: if choices.changed {
            When::NewOrChanged
        } else {
            When::New
        },
        then: match &choices.action {
            RuleAction::Move { to } => {
                let to = to.trim();
                let to = if cfg!(windows) {
                    to.replace('\\', "/")
                } else {
                    to.to_owned()
                };
                // A path that starts at a drive or at the top is not one inside the approved folder.
                if to.starts_with('/') {
                    return Err(Error::invalid(explain(Problem::Path)));
                }
                Action::SuggestMove(Folder {
                    root: folder.root,
                    path: to.trim_end_matches('/').to_owned(),
                })
            }
            RuleAction::Rename { name } => Action::SuggestRename(name.trim().to_owned()),
            RuleAction::Tell => Action::Tell,
        },
        folder,
        below: choices.below,
        conditions,
    })
}

fn choices(connection: &Connection, rule: &Rule) -> Result<RuleChoices> {
    let folder = connection
        .prepare_cached(
            "SELECT id FROM directories WHERE root_id = ?1 AND rel_path = ?2 AND rel_raw IS NULL",
        )?
        .query_row((rule.folder.root, &rule.folder.path), |row| row.get(0))
        .optional()?;
    let mut choices = RuleChoices {
        name: rule.name.clone(),
        folder: folder.unwrap_or(0),
        below: rule.below,
        changed: rule.when == When::NewOrChanged,
        types: Vec::new(),
        name_words: Vec::new(),
        text_words: Vec::new(),
        larger_than: None,
        smaller_than: None,
        action: match &rule.then {
            Action::SuggestMove(to) => RuleAction::Move {
                to: to.path.replace('/', std::path::MAIN_SEPARATOR_STR),
            },
            Action::SuggestRename(name) => RuleAction::Rename { name: name.clone() },
            Action::Tell => RuleAction::Tell,
        },
    };
    for condition in rule.conditions.iter().cloned() {
        match condition {
            Condition::Type(list) => choices.types = list,
            Condition::NameContains(list) => choices.name_words = list,
            Condition::TextContains(list) => choices.text_words = list,
            Condition::LargerThan(size) => choices.larger_than = Some(size),
            Condition::SmallerThan(size) => choices.smaller_than = Some(size),
        }
    }
    Ok(choices)
}

fn explain(problem: Problem) -> &'static str {
    match problem {
        Problem::Name => "Give the rule a name.",
        Problem::TooManyConditions => "The rule has too many conditions.",
        Problem::TooManyRules => "There are too many rules. Delete one first.",
        Problem::Words => "Use up to 50 words, each up to 100 letters long.",
        Problem::Type => "Enter plain file types, such as pdf.",
        Problem::Sizes => "No file can have a size between these two.",
        Problem::NotApproved => "Its folder is not in Nearfold any more.",
        Problem::Path => {
            "Enter a folder inside the approved folder, such as Invoices or Invoices/{year}."
        }
        Problem::SameFolder => "Files would go to the folder where they already are.",
        Problem::OtherDrive => "Files can only move to a folder on the same drive.",
        Problem::NewName => {
            "The new name needs {name} once and something beside it, such as {year}-{month} {name}."
        }
    }
}

fn refuse(problems: &[Problem]) -> Error {
    let texts: Vec<&str> = problems.iter().map(|problem| explain(*problem)).collect();
    Error::invalid(&texts.join(" "))
}

fn no_rule() -> Error {
    Error::new(ErrorCode::NotFound, "That rule no longer exists.")
}

/// Keeps a new rule, or changes the one with this number. Either way it is off after that, unless nothing
/// in it changed.
pub fn keep(connection: &Connection, id: Option<i64>, choices: &RuleChoices) -> Result<i64> {
    let rule = rule(connection, choices)?;
    change(connection, |set, roots| match id {
        None => set.add(rule, roots).map_err(|problems| refuse(&problems)),
        Some(id) => match set.change(id, rule, roots) {
            Ok(true) => Ok(id),
            Ok(false) => Err(no_rule()),
            Err(problems) => Err(refuse(&problems)),
        },
    })
}

pub fn delete(connection: &Connection, id: i64) -> Result<()> {
    change(connection, |set, _| {
        set.remove(id).then_some(()).ok_or_else(no_rule)
    })
}

pub fn turn_off(connection: &Connection, id: i64) -> Result<()> {
    change(connection, |set, _| {
        set.turn_off(id).then_some(()).ok_or_else(no_rule)
    })
}

/// Only with a complete preview of exactly this rule.
pub fn turn_on(connection: &Connection, id: i64, preview: &Preview) -> Result<()> {
    change(connection, |set, roots| {
        set.turn_on(id, preview, roots).map_err(|why| match why {
            NotTurnedOn::NoSuchRule => no_rule(),
            NotTurnedOn::OtherPreview => {
                Error::invalid("The rule was changed since its preview. Preview it again.")
            }
            NotTurnedOn::PreviewNotComplete => {
                Error::invalid("The preview was stopped before its end. Preview the rule again.")
            }
            NotTurnedOn::Broken => Error::invalid("The rule cannot work now. Edit it first."),
        })
    })
}

/// Answers what a rule asks about a file.
struct Asked<'a> {
    connection: &'a Connection,
    places: HashMap<i64, PathBuf>,
    /// The first problem, because the questions have no way to report one.
    failed: RefCell<Option<Error>>,
}

impl<'a> Asked<'a> {
    fn new(connection: &'a Connection, root: i64) -> Result<Self> {
        let (path, volume): (String, Option<String>) = connection.query_row(
            "SELECT path, volume_id FROM scan_roots WHERE id = ?1",
            [root],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let place = organise::real_root(&path, volume.as_deref())?;
        Ok(Self {
            connection,
            places: HashMap::from([(root, place)]),
            failed: RefCell::default(),
        })
    }

    fn fail(&self, error: rusqlite::Error) {
        self.failed.borrow_mut().get_or_insert(error.into());
    }

    fn read(&self, file: i64, words: &[String]) -> rusqlite::Result<Option<bool>> {
        let state: Option<bool> = self
            .connection
            .prepare_cached(
                "SELECT problem IS NULL AND partial = 0 FROM documents WHERE file_id = ?1",
            )?
            .query_row([file], |row| row.get(0))
            .optional()?;
        let Some(whole) = state else { return Ok(None) };
        let words: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
        let mut select = self
            .connection
            .prepare_cached("SELECT text FROM passages WHERE file_id = ?1")?;
        let mut rows = select.query([file])?;
        while let Some(row) = rows.next()? {
            let text = row.get::<_, String>(0)?.to_lowercase();
            if words.iter().any(|word| text.contains(word)) {
                return Ok(Some(true));
            }
        }
        Ok(whole.then_some(false))
    }

    /// The files of a query that starts with `FILE`, and has a last column that says whether it is new.
    fn each<T>(
        &self,
        sql: &str,
        values: impl Params,
        action: impl FnOnce(&mut dyn Iterator<Item = File>) -> T,
    ) -> Result<T> {
        let mut select = self.connection.prepare(sql)?;
        let rows = select.query_map(values, |row| {
            let day: Option<String> = row.get(6)?;
            Ok(File {
                id: row.get(0)?,
                folder: Folder {
                    root: row.get(1)?,
                    path: row.get(2)?,
                },
                name: row.get(3)?,
                size: row.get::<_, i64>(4)?.max(0) as u64,
                cloud_only: platform::is_cloud_only(row.get(5)?),
                modified: day.and_then(|day| {
                    let mut parts = day.split(' ');
                    Some((
                        parts.next()?.parse().ok()?,
                        parts.next()?.parse().ok()?,
                        parts.next()?.parse().ok()?,
                    ))
                }),
                happened: if row.get(7)? {
                    Happened::New
                } else {
                    Happened::Changed
                },
            })
        })?;
        let mut files = rows.map_while(|file| file.map_err(|error| self.fail(error)).ok());
        let result = action(&mut files);
        match self.failed.borrow_mut().take() {
            Some(error) => Err(error),
            None => Ok(result),
        }
    }
}

impl Facts for Asked<'_> {
    fn text_contains(&self, file: i64, words: &[String]) -> Option<bool> {
        self.read(file, words).unwrap_or_else(|error| {
            self.fail(error);
            None
        })
    }

    fn name_taken(&self, folder: &Folder, name: &str) -> bool {
        let Some(root) = self.places.get(&folder.root) else {
            return true;
        };
        let path = root
            .join(platform::stored_path(&folder.path, None))
            .join(name);
        // What cannot be looked at counts as taken.
        !platform::inspect(&path).is_err_and(|error| {
            matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            )
        })
    }
}

fn problem(blocked: Option<Blocked>) -> Option<String> {
    blocked.map(|blocked| {
        match blocked {
            Blocked::CloudOnly => "cloud_only",
            Blocked::Program => "program",
            Blocked::NoDate => "no_date",
            Blocked::BadName => "bad_name",
        }
        .to_owned()
    })
}

/// Tries a rule on the files that are there now, as if each were new. Changes nothing.
pub fn preview(
    connection: &Connection,
    id: i64,
    choices: &RuleChoices,
    cancel: &AtomicBool,
) -> Result<(RulePreview, Preview)> {
    let rule = rule(connection, choices)?;
    let roots = roots(connection)?;
    let problems = nearfold_rules::check(&rule, &roots);
    if !problems.is_empty() {
        return Err(refuse(&problems));
    }
    let asked = Asked::new(connection, rule.folder.root)?;
    let sql = format!(
        "{FILE}, 1 FROM files f JOIN directories d ON d.id = f.dir_id
         WHERE {LISTED} AND d.root_id = ?1
             AND (d.rel_path = ?2 OR ?3 AND (?2 = '' OR substr(d.rel_path, 1, length(?2) + 1) = ?2 || '/'))
         ORDER BY d.rel_path COLLATE NOCASE, f.name COLLATE NOCASE"
    );
    let preview = asked.each(
        &sql,
        (rule.folder.root, &rule.folder.path, rule.below),
        |files| nearfold_rules::preview(&rule, &roots, files, &asked, cancel),
    )?;
    let outcome = preview.outcome();
    let base = roots
        .iter()
        .find(|root| root.id == rule.folder.root)
        .map(|root| root.name.clone())
        .unwrap_or_default();
    let shown = |folder: &Folder| platform::display_folder(&base, &folder.path);
    let files = outcome
        .proposals
        .iter()
        .map(|one| {
            let (new_folder, new_name, renamed) = match &one.proposed {
                Proposed::Move { to, name, numbered } => {
                    (Some(shown(to)), Some(name.clone()), *numbered)
                }
                Proposed::Rename { name, numbered } => (None, Some(name.clone()), *numbered),
                Proposed::Tell => (None, None, false),
            };
            RuleMatch {
                file_id: one.file,
                name: one.name.clone(),
                display_folder: shown(&one.from),
                new_folder,
                new_name,
                renamed,
                problem: problem(one.blocked),
            }
        })
        .collect();
    let answer = RulePreview {
        id,
        text: nearfold_rules::describe(&rule, &roots),
        files,
        matches: outcome.matches,
        unknown: outcome.unknown,
        cancelled: outcome.cancelled,
    };
    Ok((answer, preview))
}

/// What the rules that are on suggest for the new files of one approved folder. Changes nothing.
pub fn suggest(
    connection: &Connection,
    data: &Path,
    id: i64,
    root: i64,
    cancel: &AtomicBool,
) -> Result<(RuleSuggestions, Draft)> {
    let (set, _) = load(connection)?;
    let roots = roots(connection)?;
    let place = roots
        .iter()
        .find(|one| one.id == root)
        .ok_or_else(|| Error::new(ErrorCode::NotFound, "That folder is not in Nearfold."))?;
    let asked = Asked::new(connection, root)?;
    // What Nearfold moved itself, or put back when the person undid it, is not suggested again.
    let done = organise::handled(data, &place.name)?;
    let sql = format!(
        "{FILE}, n.is_new FROM rule_news n JOIN files f ON f.id = n.file_id
         JOIN directories d ON d.id = f.dir_id
         WHERE {LISTED} AND d.root_id = ?1
         ORDER BY d.rel_path COLLATE NOCASE, f.name COLLATE NOCASE"
    );
    let mut dates =
        connection.prepare_cached("SELECT size, modified_ns, file_id FROM files WHERE id = ?1")?;
    let mut facts = |file: i64| -> rusqlite::Result<(i64, Option<i64>, Option<Vec<u8>>)> {
        dates.query_row([file], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
    };
    let outcome = asked.each(&sql, [root], |files| {
        let files = files.filter(|file| match facts(file.id) {
            Ok((size, modified, _)) => {
                let path = organise::join(&file.folder.path, &file.name);
                !done.contains(&(platform::compare_key(&path), size, modified))
            }
            Err(error) => {
                asked.fail(error);
                false
            }
        });
        set.suggest(&roots, files, &asked, cancel)
    })?;
    if outcome.cancelled {
        return Err(Error::new(ErrorCode::Unavailable, "Stopped."));
    }
    let name_of = |id: i64| {
        let entry = set.entries().iter().find(|entry| entry.id() == id);
        entry.map_or_else(String::new, |entry| entry.rule().name.clone())
    };
    let (mut items, mut moves) = (Vec::new(), Vec::new());
    let (mut files, mut told) = (Vec::new(), Vec::new());
    for one in &outcome.proposals {
        let (to, name, renamed) = match &one.proposed {
            Proposed::Move { to, name, numbered } => (&to.path, name, *numbered),
            Proposed::Rename { name, numbered } => (&one.from.path, name, *numbered),
            Proposed::Tell => {
                if let Some(file) = one_file(connection, one.file)? {
                    told.push(ToldFile {
                        rule: name_of(one.rule),
                        file,
                    });
                }
                continue;
            }
        };
        let (size, modified_ns, file_id) = facts(one.file)?;
        files.push(RuleReason {
            file_id: one.file,
            rule: name_of(one.rule),
        });
        items.push(PlanItem {
            number: items.len() as i64,
            name: one.name.clone(),
            folder: one.from.path.clone(),
            new_folder: to.clone(),
            new_name: name.clone(),
            renamed,
            problem: problem(one.blocked),
        });
        moves.push(Move {
            from: organise::join(&one.from.path, &one.name),
            to: organise::join(to, name),
            size,
            modified_ns,
            file_id,
        });
    }
    let plan = Plan {
        id,
        folder: place.name.clone(),
        by: SortBy::Rules,
        items,
        more: outcome.matches > outcome.proposals.len(),
    };
    let draft = Draft {
        shown: plan.clone(),
        root: place.name.clone(),
        volume: place.volume.clone(),
        moves,
    };
    let suggestions = RuleSuggestions {
        plan,
        files,
        told,
        unknown: outcome.unknown,
        broken: outcome.broken.iter().map(|id| name_of(*id)).collect(),
    };
    Ok((suggestions, draft))
}

/// The person has dealt with these files. A rule speaks of them again only when they change.
pub fn dismiss(connection: &Connection, files: &[i64]) -> Result<()> {
    let transaction = connection.unchecked_transaction()?;
    for file in files {
        transaction.execute("DELETE FROM rule_news WHERE file_id = ?1", [file])?;
    }
    transaction.commit()?;
    Ok(())
}
