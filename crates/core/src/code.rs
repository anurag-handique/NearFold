//! DEV-01, DEV-02 and DEV-03: code files grouped into projects, and the definitions and comments in them.
//!
//! The rules are in `neofile_code_map`. Projects come from the names in the index, each time they are asked
//! for. Definitions and comments come from the text in the index and are kept with it. No file is opened here,
//! and nothing in a project is ever run.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::platform;
use crate::search::{self, Binds};
use crate::texts;
use crate::types::{FileRow, Page};
use neofile_code_map::{
    Config, Ecosystem, FileInfo, Groups, Kind, Language, Limits, Role, group, outline,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::time::Duration;

/// The endings that [`Language::of`] knows, so that the database can leave out the rest.
pub(crate) const CODE: &str =
    "('rs','ts','mts','cts','tsx','js','mjs','cjs','jsx','py','pyi','pyw')";
/// The most files of one approved folder that are sorted into projects.
const FILES: i64 = 500_000;
/// For one file. An ordinary one takes a few milliseconds.
const TIME: Duration = Duration::from_secs(3);
const PROJECTS: usize = 1000;
const CONFIGS: usize = 500;
const PAGE: i64 = 50;
/// Of a comment that is shown.
const SHOWN: usize = 240;
/// Files that an explanation is based on. It reads a small part of these, and says so.
const EXPLAINED: usize = 60;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeProject {
    /// The folder's number in the index.
    pub folder_id: i64,
    pub name: String,
    pub display_path: String,
    /// `rust`, `node` or `python`.
    pub made_for: Vec<&'static str>,
    /// Without installed packages and build results. Files of a project inside count there only.
    pub files: i64,
    pub code_files: i64,
    pub configs: i64,
    /// The folder of the project around this one.
    pub inside: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeMap {
    pub projects: Vec<CodeProject>,
    /// Code files whose definitions can be searched, and those waiting for it.
    pub outlined: i64,
    pub waiting: i64,
    /// There are more projects or files than were looked at.
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    pub file: FileRow,
    /// `package`, `lock`, `language`, `style`, `build`, `test`, `automation`, `editor`, `git` or `environment`.
    pub what: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CodeSearch {
    Definitions,
    Comments,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeHit {
    pub file: FileRow,
    /// `function`, `method`, `struct`, `enum`, `union`, `trait`, `type`, `constant`, `variable`, `module`, `macro`
    /// or `comment`.
    pub what: String,
    /// The name, or the start of the comment. Plain text.
    pub text: String,
    pub inside: Option<String>,
    pub line: i64,
}

/// Leaves out the name and the text.
impl std::fmt::Debug for CodeHit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "CodeHit({}, line {})", self.file.id, self.line)
    }
}

/// Code files that were read and have no outline yet.
fn without() -> String {
    format!(
        "SELECT t.file_id FROM documents t JOIN files f ON f.id = t.file_id
         WHERE t.problem IS NULL AND f.ext IN {CODE}
             AND NOT EXISTS (SELECT 1 FROM code_outlines o WHERE o.file_id = t.file_id)"
    )
}

pub fn any_without(connection: &Connection) -> Result<bool> {
    Ok(
        connection.query_row(&format!("SELECT EXISTS ({})", without()), [], |row| {
            row.get(0)
        })?,
    )
}

/// Finds the definitions and comments of code files that have none yet, from the text in the index. False when it
/// was asked to stop.
pub fn add_missing(connection: &Connection, may_continue: impl Fn() -> bool) -> Result<bool> {
    let files: Vec<i64> = connection
        .prepare(&without())?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for file in files {
        if !may_continue() {
            return Ok(false);
        }
        add(connection, file)?;
    }
    Ok(true)
}

fn add(connection: &Connection, file: i64) -> Result<()> {
    let place: Option<(String, i64)> = connection
        .prepare_cached(
            "SELECT CASE d.rel_path WHEN '' THEN f.name ELSE d.rel_path || '/' || f.name END,
                 coalesce((SELECT max(id) FROM passages WHERE file_id = f.id), 0)
             FROM files f JOIN directories d ON d.id = f.dir_id WHERE f.id = ?1",
        )?
        .query_row([file], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let Some((path, newest)) = place else {
        return Ok(());
    };
    // Installed packages are other people's code. Searching them would bury the person's own.
    let own = group(&with_projects(connection, file, &path)?).files[0].role != Role::Generated;
    let found = match Language::of(&path).filter(|_| own) {
        Some(language) => outline(
            &whole(connection, file)?,
            language,
            &Limits {
                time: TIME,
                ..Limits::default()
            },
            &|| false,
        ),
        None => Ok(Default::default()),
    };
    let transaction = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let (problem, found) = match found {
        Ok(found) => (None, found),
        Err(reason) => (Some(reason.code()), Default::default()),
    };
    // Not if the text was read again meanwhile. The next job looks at it then.
    let added = transaction
        .prepare_cached(
            "INSERT OR IGNORE INTO code_outlines (file_id, problem, partial)
             SELECT t.file_id, ?2, ?3 FROM documents t WHERE t.file_id = ?1
                 AND coalesce((SELECT max(id) FROM passages WHERE file_id = ?1), 0) = ?4",
        )?
        .execute((file, problem, found.truncated, newest))?;
    if added > 0 {
        let mut insert = transaction.prepare_cached(
            "INSERT INTO code_definitions (file_id, kind, name, inside, line) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for one in &found.definitions {
            insert.execute((file, kind(one.kind), &one.name, &one.inside, one.line))?;
        }
        let mut insert = transaction.prepare_cached(
            "INSERT INTO code_comments (file_id, line, text) VALUES (?1, ?2, ?3)",
        )?;
        for one in &found.comments {
            insert.execute((file, one.first_line, &one.text))?;
        }
    }
    transaction.commit()?;
    Ok(())
}

/// The path, and the project files in folders around it when the path could be a build result: a folder is called
/// "build" or "target" for other reasons too, so only one beside a project file counts.
fn with_projects(connection: &Connection, file: i64, path: &str) -> Result<Vec<String>> {
    let mut paths = vec![path.to_owned()];
    let folders: Vec<&str> = path.split('/').rev().skip(1).collect();
    if !["target", "dist", "build", "coverage"]
        .iter()
        .any(|name| folders.contains(name))
    {
        return Ok(paths);
    }
    let mut select = connection.prepare_cached(
        "SELECT p.name FROM files f JOIN directories own ON own.id = f.dir_id
         JOIN directories d ON d.root_id = own.root_id AND d.rel_path = ?2 AND d.rel_raw IS NULL
         JOIN files p ON p.dir_id = d.id
         WHERE f.id = ?1 AND p.missing_ns IS NULL AND p.name IN ('Cargo.toml', 'package.json', 'deno.json',
             'deno.jsonc', 'pyproject.toml', 'setup.py', 'setup.cfg', 'tsconfig.json', 'jsconfig.json',
             'requirements.txt', 'Pipfile')",
    )?;
    let mut folder = path;
    while !folder.is_empty() {
        folder = folder.rsplit_once('/').map_or("", |(around, _)| around);
        let names = select
            .query_map((file, folder), |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        paths.extend(names.into_iter().map(|name| {
            if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            }
        }));
    }
    Ok(paths)
}

/// Removes everything about code. Much faster than row by row.
pub fn forget_all(transaction: &Connection) -> Result<()> {
    for table in ["code_definitions", "code_comments"] {
        let trigger: String = transaction.query_row(
            "SELECT sql FROM sqlite_schema WHERE type = 'trigger' AND name = ?1",
            [format!("{table}_ad")],
            |row| row.get(0),
        )?;
        transaction.execute_batch(&format!(
            "DROP TRIGGER {table}_ad;
             DELETE FROM {table};
             INSERT INTO {table}_fts({table}_fts) VALUES ('delete-all');
             {trigger};"
        ))?;
    }
    transaction.execute("DELETE FROM code_outlines", [])?;
    Ok(())
}

/// The text of a file with every line at its own number again: blank lines between passages are not stored.
fn whole(connection: &Connection, file: i64) -> Result<String> {
    let mut select = connection.prepare_cached(
        "SELECT number, text FROM passages WHERE file_id = ?1 AND inside IS NULL ORDER BY id",
    )?;
    let mut rows = select.query([file])?;
    let (mut text, mut line) = (String::new(), 1);
    while let Some(row) = rows.next()? {
        let number: i64 = row.get::<_, Option<i64>>(0)?.unwrap_or(line);
        // The rest of a very long line has that line's number.
        let blank = number.saturating_sub(line).clamp(0, 1 << 22);
        text.extend(std::iter::repeat_n('\n', blank as usize));
        let part = row.get_ref(1)?.as_str().unwrap_or_default();
        text.push_str(part);
        line += blank + part.bytes().filter(|byte| *byte == b'\n').count() as i64;
    }
    Ok(text)
}

/// Every file of one approved folder, sorted into projects.
struct Sorted {
    /// File, its folder, and the path of both below the approved folder.
    files: Vec<(i64, i64, String)>,
    groups: Groups,
    cut: bool,
}

impl Sorted {
    fn load(connection: &Connection, root: i64) -> Result<Self> {
        let mut files: Vec<(i64, i64, String)> = connection
            .prepare_cached(
                "SELECT f.id, f.dir_id,
                     CASE d.rel_path WHEN '' THEN f.name ELSE d.rel_path || '/' || f.name END
                 FROM directories d JOIN files f ON f.dir_id = d.id
                 WHERE d.root_id = ?1 AND f.missing_ns IS NULL AND f.name_raw IS NULL AND d.rel_raw IS NULL
                 LIMIT ?2",
            )?
            .query_map((root, FILES + 1), |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let cut = files.len() as i64 > FILES;
        files.truncate(FILES as usize);
        let paths: Vec<&str> = files.iter().map(|(.., path)| path.as_str()).collect();
        let groups = group(&paths);
        Ok(Self { files, groups, cut })
    }

    fn all(&self) -> impl Iterator<Item = (&(i64, i64, String), &FileInfo)> {
        self.files.iter().zip(&self.groups.files)
    }
}

fn roots(connection: &Connection) -> Result<Vec<(i64, String)>> {
    Ok(connection
        .prepare_cached("SELECT id, path FROM scan_roots ORDER BY id")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

impl Engine {
    /// The projects in all approved folders. Reads the index only.
    pub fn code_map(&self) -> Result<CodeMap> {
        let connection = self.with(|index| index.own_reader())?;
        let moment = connection.unchecked_transaction()?;
        let (mut projects, mut cut) = (Vec::new(), false);
        for (root, root_path) in roots(&moment)? {
            let sorted = Sorted::load(&moment, root)?;
            cut |= sorted.cut;
            let mut counts = vec![(0, 0, 0); sorted.groups.projects.len()];
            for (_, info) in sorted.all() {
                if let Some(at) = info.project
                    && info.role != Role::Generated
                {
                    counts[at].0 += 1;
                    counts[at].1 += i64::from(info.role == Role::Source);
                    counts[at].2 += i64::from(matches!(info.role, Role::Config(_)));
                }
            }
            let mut ids = Vec::new();
            for project in &sorted.groups.projects {
                let id: Option<i64> = moment
                    .prepare_cached(
                        "SELECT id FROM directories WHERE root_id = ?1 AND rel_path = ?2 AND rel_raw IS NULL",
                    )?
                    .query_row((root, &project.folder), |row| row.get(0))
                    .optional()?;
                ids.push(id);
            }
            for (at, project) in sorted.groups.projects.iter().enumerate() {
                let Some(folder_id) = ids[at] else { continue };
                if projects.len() == PROJECTS {
                    cut = true;
                    break;
                }
                let display_path = platform::display_folder(&root_path, &project.folder);
                let (files, code_files, configs) = counts[at];
                projects.push(CodeProject {
                    folder_id,
                    name: display_path
                        .rsplit(['/', '\\'])
                        .find(|part| !part.is_empty())
                        .unwrap_or(&display_path)
                        .to_owned(),
                    display_path,
                    made_for: project
                        .ecosystems
                        .iter()
                        .map(|one| made_for(*one))
                        .collect(),
                    files,
                    code_files,
                    configs,
                    inside: project.inside.and_then(|at| ids[at]),
                });
            }
        }
        let count = |sql: &str| moment.query_row(sql, [], |row| row.get(0));
        Ok(CodeMap {
            projects,
            outlined: count("SELECT count(*) FROM code_outlines WHERE problem IS NULL")?,
            waiting: count(&format!("SELECT count(*) FROM ({})", without()))?,
            cut,
        })
    }

    /// The configuration files of one project, or of all approved folders. At most 500.
    pub fn code_configs(&self, project: Option<i64>) -> Result<Vec<ConfigFile>> {
        let connection = self.with(|index| index.own_reader())?;
        let moment = connection.unchecked_transaction()?;
        let within = project.map(|id| folder(&moment, id)).transpose()?;
        let mut found = Vec::new();
        for (root, _) in roots(&moment)? {
            if within.as_ref().is_some_and(|(of, _)| *of != root) {
                continue;
            }
            let sorted = Sorted::load(&moment, root)?;
            let wanted = match &within {
                Some((_, path)) => {
                    let at = sorted
                        .groups
                        .projects
                        .iter()
                        .position(|one| one.folder == *path);
                    Some(at.ok_or_else(|| Error::invalid("That folder is no longer a project."))?)
                }
                None => None,
            };
            for ((file, ..), info) in sorted.all() {
                let Role::Config(config) = info.role else {
                    continue;
                };
                if wanted.is_some() && info.project != wanted {
                    continue;
                }
                if found.len() == CONFIGS {
                    return Ok(found);
                }
                if let Some(file) = row(&moment, *file)? {
                    found.push(ConfigFile {
                        file,
                        what: config_name(config),
                    });
                }
            }
        }
        Ok(found)
    }

    /// Definitions whose name has all the words in it, or comments with the words. The best first.
    pub fn search_code(
        &self,
        text: &str,
        what: CodeSearch,
        project: Option<i64>,
        cursor: Option<&str>,
    ) -> Result<Page<CodeHit>> {
        let start = match cursor {
            Some(cursor) => cursor
                .parse::<u32>()
                .map_err(|_| Error::invalid("The next page could not be found."))?,
            None => 0,
        };
        if text.len() > 1000 {
            return Err(Error::invalid("Search for fewer words."));
        }
        self.with(|index| {
            let connection = index.own_reader()?;
            search::prepare(&connection)?;
            find(&connection, text, what, project, i64::from(start))
        })
    }
}

fn find(
    connection: &Connection,
    text: &str,
    what: CodeSearch,
    project: Option<i64>,
    start: i64,
) -> Result<Page<CodeHit>> {
    let mut binds = Binds::default();
    let (table, columns, matches, order) = match what {
        CodeSearch::Definitions => {
            let text = text.replace(char::is_control, " ").to_lowercase();
            let words: Vec<&str> = text.split_whitespace().collect();
            if words.len() > 10 {
                return Err(Error::invalid("Search for fewer words."));
            }
            let Some(first) = words.first() else {
                return Ok(nothing());
            };
            let first = binds.text(*first);
            let order = format!("name_rank(c.name, {first}), length(c.name), c.id");
            let matches = words
                .iter()
                .map(|word| {
                    if word.chars().count() < 3 {
                        return format!("contains_text(c.name, {})", binds.text(*word));
                    }
                    let quoted = binds.text(format!("\"{}\"", word.replace('"', "\"\"")));
                    format!(
                        "c.id IN (SELECT rowid FROM code_definitions_fts WHERE code_definitions_fts MATCH {quoted})"
                    )
                })
                .collect::<Vec<_>>()
                .join(" AND ");
            (
                "code_definitions c",
                "c.kind, c.name, c.inside, c.line",
                matches,
                order,
            )
        }
        CodeSearch::Comments => {
            let Some(expression) = texts::expression(text)? else {
                return Ok(nothing());
            };
            let wanted = binds.text(expression);
            (
                "code_comments_fts x JOIN code_comments c ON c.id = x.rowid",
                "'comment', c.text, NULL, c.line",
                format!("x.code_comments_fts MATCH {wanted}"),
                "x.rank, c.id".to_owned(),
            )
        }
    };
    let within = match project {
        None => String::new(),
        Some(id) => {
            let (root, path) = folder(connection, id)?;
            let (root, path) = (binds.number(root), binds.text(path));
            format!(
                "AND d.root_id = {root} AND ({path} = '' OR d.rel_path = {path}
                     OR substr(d.rel_path, 1, length({path}) + 1) = {path} || '/')"
            )
        }
    };
    let (take, skip) = (binds.number(PAGE + 1), binds.number(start));
    let sql = format!(
        "SELECT f.id, {columns} FROM {table} JOIN files f ON f.id = c.file_id
             JOIN directories d ON d.id = f.dir_id
         WHERE {matches} AND f.missing_ns IS NULL {within}
         ORDER BY {order} LIMIT {take} OFFSET {skip}"
    );
    let mut select = connection.prepare(&sql)?;
    let mut rows = select.query(rusqlite::params_from_iter(binds.0.iter()))?;
    let (mut items, mut more) = (Vec::new(), false);
    while let Some(found) = rows.next()? {
        if items.len() as i64 == PAGE {
            more = true;
            break;
        }
        let Some(file) = row(connection, found.get(0)?)? else {
            continue;
        };
        let text: String = found.get(2)?;
        let mut shown: String = text.chars().take(SHOWN).collect();
        if shown.len() < text.len() {
            shown.push('…');
        }
        items.push(CodeHit {
            file,
            what: found.get(1)?,
            text: shown,
            inside: found.get(3)?,
            line: found.get(4)?,
        });
    }
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + PAGE).to_string()),
    })
}

fn nothing() -> Page<CodeHit> {
    Page {
        items: Vec::new(),
        next_cursor: None,
    }
}

/// The files that say most about what the code in a folder is for, those first. Never files that may hold
/// passwords, lists written by a tool, installed packages or build results. True when some were left out.
pub fn to_explain(connection: &Connection, id: i64) -> Result<(Vec<i64>, bool)> {
    let (root, path) = folder(connection, id)?;
    let sorted = Sorted::load(connection, root)?;
    let start = if path.is_empty() {
        String::new()
    } else {
        format!("{path}/")
    };
    let mut any_code = false;
    let mut found: BTreeSet<(u8, usize, &str, i64)> = BTreeSet::new();
    for ((file, _, path), info) in sorted.all() {
        let Some(below) = path.strip_prefix(&start) else {
            continue;
        };
        let depth = below.matches('/').count();
        let name = below.rsplit('/').next().unwrap_or_default().to_lowercase();
        let rank = match info.role {
            Role::Other if name.starts_with("readme") => 0,
            Role::Config(Config::Package) => 1,
            Role::Source => {
                any_code = true;
                2
            }
            _ => continue,
        };
        found.insert((rank, depth, below, *file));
    }
    if !any_code {
        return Err(Error::invalid(
            "There is no code here that Neofile can explain. It knows Rust, TypeScript, JavaScript and Python.",
        ));
    }
    let more = found.len() > EXPLAINED;
    // The start of a program says more than its settings, so these take a few places only.
    let few = |rank| found.iter().filter(move |one| one.0 == rank);
    let files = few(0).take(3).chain(few(1).take(3)).chain(few(2));
    Ok((files.take(EXPLAINED).map(|one| one.3).collect(), more))
}

fn folder(connection: &Connection, id: i64) -> Result<(i64, String)> {
    connection
        .prepare_cached(
            "SELECT root_id, rel_path FROM directories WHERE id = ?1 AND rel_raw IS NULL",
        )?
        .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?
        .ok_or_else(|| {
            Error::new(
                crate::error::ErrorCode::NotFound,
                "That folder is no longer listed. Scan again.",
            )
        })
}

fn row(connection: &Connection, file: i64) -> Result<Option<FileRow>> {
    Ok(connection
        .prepare_cached(search::ONE_FILE)?
        .query_row([file], search::read_row)
        .optional()?)
}

fn made_for(ecosystem: Ecosystem) -> &'static str {
    match ecosystem {
        Ecosystem::Rust => "rust",
        Ecosystem::Node => "node",
        Ecosystem::Python => "python",
    }
}

fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Function => "function",
        Kind::Method => "method",
        Kind::Struct => "struct",
        Kind::Enum => "enum",
        Kind::Union => "union",
        Kind::Trait => "trait",
        Kind::Type => "type",
        Kind::Constant => "constant",
        Kind::Variable => "variable",
        Kind::Module => "module",
        Kind::Macro => "macro",
    }
}

fn config_name(config: Config) -> &'static str {
    match config {
        Config::Package => "package",
        Config::Lock => "lock",
        Config::Language => "language",
        Config::Style => "style",
        Config::Build => "build",
        Config::Test => "test",
        Config::Automation => "automation",
        Config::Editor => "editor",
        Config::Git => "git",
        Config::Environment => "environment",
    }
}
