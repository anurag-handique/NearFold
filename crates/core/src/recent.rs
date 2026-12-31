//! Recently changed and opened files (SRC-08), and where files were before (ADV-02). Everything comes from
//! the index; no file is opened or looked at.

use crate::automatic::local_time;
use crate::error::{Error, ErrorCode, Result};
use crate::platform;
use crate::policy::{self, ExclusionKind, SystemFolders};
use crate::search;
use crate::settings;
use crate::types::{
    FileRow, FormerPlace, FoundAgain, HowSure, PrivateFolder, RecentFile, RecentFiles, RecentGroup,
    RecentKind, RecentMore, RecentPeriod, WhereNow,
};
use nearfold_recent::{
    self as recent, CANDIDATES_SQL, File, Ignore, Item, Kind, Options, Period, Rules,
};
use nearfold_watch::{self as trail, Evidence, Now};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

/// The newest files that are looked at. Copying a large folder can bring in more.
const LOOKED_AT: usize = 5000;
const ANSWERS: usize = 20;
/// How long former places are kept, and how many.
const TRAIL_DAYS: i64 = 180;
const TRAIL_ROWS: i64 = 50_000;
/// The same for what file rules have not dealt with.
const NEWS_DAYS: i64 = 30;
const NEWS_ROWS: i64 = 10_000;
/// Scans that watching started. A busy folder has many each day.
const WATCH_SCANS: i64 = 100;
const DAY_NS: i64 = 86_400_000_000_000;

pub fn list(connection: &Connection, system: &SystemFolders) -> Result<RecentFiles> {
    let options = Options::new(platform::now_ns(), local_time(connection)?.offset);
    let oldest = options.now_ns - i64::from(options.days) * DAY_NS;
    let mut files: BTreeMap<i64, File> = connection
        .prepare_cached(CANDIDATES_SQL)?
        .query_map(params![oldest, i64::MAX, LOOKED_AT as i64], |row| {
            Ok(File {
                id: row.get(0)?,
                root_id: row.get(1)?,
                root: row.get(2)?,
                folder: row.get(3)?,
                name: row.get(4)?,
                modified_ns: row.get(5)?,
                created_ns: row.get(6)?,
                ..File::default()
            })
        })?
        .map(|file| file.map(|file| (file.id, file)))
        .collect::<rusqlite::Result<_>>()?;
    let cut = files.len() == LOOKED_AT;
    let remembers_opened = settings::is_on(connection, settings::REMEMBER_OPENED)?;
    if remembers_opened {
        let mut select = connection.prepare_cached(
            "SELECT f.id, d.root_id, r.path, d.rel_path, f.name, f.modified_ns, f.created_ns,
                    o.opened_ns, o.opens
             FROM opened_files o JOIN files f ON f.id = o.file_id JOIN directories d ON d.id = f.dir_id
             JOIN scan_roots r ON r.id = d.root_id
             WHERE f.missing_ns IS NULL AND o.opened_ns >= ?1",
        )?;
        let mut rows = select.query([oldest])?;
        while let Some(row) = rows.next()? {
            let file = File {
                id: row.get(0)?,
                root_id: row.get(1)?,
                root: row.get(2)?,
                folder: row.get(3)?,
                name: row.get(4)?,
                modified_ns: row.get(5)?,
                created_ns: row.get(6)?,
                opened_ns: row.get(7)?,
                opens: row.get(8)?,
            };
            files.insert(file.id, file);
        }
    }
    let mut files: Vec<File> = files.into_values().collect();
    if !settings::is_on(connection, settings::INCLUDE_OFFLINE)? {
        let away: HashSet<i64> = connection
            .prepare_cached("SELECT id FROM scan_roots WHERE status = 'unavailable'")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        files.retain(|file| !away.contains(&file.root_id));
    }
    let rules = rules(connection, system)?;
    let paths: HashMap<i64, &str> = files
        .iter()
        .map(|file| (file.root_id, file.root.as_str()))
        .collect();
    let show = |items: Vec<Item>| -> Result<Vec<RecentFile>> {
        let mut shown = Vec::new();
        for item in items {
            if let Some(file) = one_file(connection, item.id)? {
                shown.push(RecentFile {
                    file,
                    kind: match item.kind {
                        Kind::Opened => RecentKind::Opened,
                        Kind::Added => RecentKind::Added,
                        Kind::Changed => RecentKind::Changed,
                    },
                    at_ms: item.at_ns.div_euclid(1_000_000),
                });
            }
        }
        Ok(shown)
    };
    let mut groups = Vec::new();
    for group in recent::recent(&files, &rules, &options) {
        groups.push(RecentGroup {
            period: match group.period {
                Period::Today => RecentPeriod::Today,
                Period::Yesterday => RecentPeriod::Yesterday,
                Period::PastWeek => RecentPeriod::PastWeek,
                Period::Earlier => RecentPeriod::Earlier,
            },
            files: show(group.items)?,
            more: group
                .more
                .into_iter()
                .map(|more| RecentMore {
                    display_folder: platform::display_folder(
                        paths.get(&more.root_id).copied().unwrap_or_default(),
                        &more.folder,
                    ),
                    files: more.count,
                })
                .collect(),
        });
    }
    let mut few = options;
    few.limit = 10;
    Ok(RecentFiles {
        groups,
        often: show(recent::often(&files, &rules, &few))?,
        remembers_opened,
        cut,
    })
}

pub fn one_file(connection: &Connection, id: i64) -> Result<Option<FileRow>> {
    Ok(connection
        .prepare_cached(search::ONE_FILE)?
        .query_row([id], search::read_row)
        .optional()?)
}

/// Remembers that the person opened a file from Nearfold, if they want that. Nothing is noted about a file
/// that these lists leave out.
pub fn opened(connection: &Connection, system: &SystemFolders, file: i64) -> Result<()> {
    if settings::is_on(connection, settings::REMEMBER_OPENED)? {
        let place = connection
            .prepare_cached(
                "SELECT d.root_id, r.path, d.rel_path, f.name FROM files f
                 JOIN directories d ON d.id = f.dir_id JOIN scan_roots r ON r.id = d.root_id
                 WHERE f.id = ?1",
            )?
            .query_row([file], |row| {
                Ok(File {
                    root_id: row.get(0)?,
                    root: row.get(1)?,
                    folder: row.get(2)?,
                    name: row.get(3)?,
                    ..File::default()
                })
            })
            .optional()?;
        let rules = rules(connection, system)?;
        if !place.is_some_and(|place| rules.allows(&place)) {
            return Ok(());
        }
        connection.execute(
            "INSERT INTO opened_files (file_id, opened_ns, opens)
             SELECT id, ?2, 1 FROM files WHERE id = ?1
             ON CONFLICT (file_id) DO UPDATE SET opened_ns = excluded.opened_ns, opens = opens + 1",
            (file, platform::now_ns()),
        )?;
    }
    Ok(())
}

pub fn forget_opened(connection: &Connection) -> Result<()> {
    connection.execute("DELETE FROM opened_files", [])?;
    Ok(())
}

pub fn forget_trail(connection: &Connection) -> Result<()> {
    Ok(trail::clear(connection)?)
}

/// Where files with this name were, and where they may be now.
pub fn where_is(connection: &Connection, text: &str) -> Result<Vec<FormerPlace>> {
    let mut places = Vec::new();
    for answer in trail::where_is(connection, text, ANSWERS)? {
        let (now, found) = match answer.now {
            Now::Moved(file) => (WhereNow::Moved, vec![(file, HowSure::Followed)]),
            Now::Maybe(matches) => {
                let sure = |evidence| match evidence {
                    Evidence::SameFile => HowSure::SameFile,
                    Evidence::SameContents => HowSure::SameContents,
                    Evidence::SameNameSizeAndDate => HowSure::SameNameSizeAndDate,
                };
                let matches = matches.iter().map(|one| (one.file, sure(one.evidence)));
                (WhereNow::Maybe, matches.collect())
            }
            Now::NotListed => (WhereNow::NotListed, Vec::new()),
        };
        let mut files = Vec::new();
        for (file, how_sure) in found {
            if let Some(file) = one_file(connection, file)? {
                files.push(FoundAgain { file, how_sure });
            }
        }
        places.push(FormerPlace {
            name: answer.name,
            display_folder: answer.display_folder,
            noticed_ms: answer.noticed_ns.div_euclid(1_000_000),
            now,
            files,
        });
    }
    Ok(places)
}

/// What is never shown in recent files: what a scan skips, and private folders.
fn rules(connection: &Connection, system: &SystemFolders) -> Result<Rules> {
    let mut rules = skipped(connection, system)?;
    for folder in private_folders(connection)? {
        rules.private(&folder.display_path);
    }
    Ok(rules)
}

/// What a scan skips.
fn skipped(connection: &Connection, system: &SystemFolders) -> Result<Rules> {
    let mut rules = Rules::new();
    for rule in policy::list_exclusions(connection)? {
        let kind = match rule.kind {
            ExclusionKind::Path => Ignore::Path,
            ExclusionKind::DirName => Ignore::FolderName,
            ExclusionKind::Extension => Ignore::Extension,
        };
        rules.ignore(rule.root_id, kind(rule.pattern));
    }
    if settings::is_on(connection, settings::SKIP_SYSTEM)? {
        for folder in &system.0 {
            rules.ignore(None, Ignore::Path(platform::display_path(folder)));
        }
        for name in platform::SYSTEM_FOLDER_NAMES {
            rules.ignore(None, Ignore::FolderName((*name).to_owned()));
        }
    }
    Ok(rules)
}

pub fn private_folders(connection: &Connection) -> Result<Vec<PrivateFolder>> {
    let mut select = connection
        .prepare_cached("SELECT id, path FROM private_folders ORDER BY path COLLATE NOCASE")?;
    let rows = select.query_map([], |row| {
        Ok(PrivateFolder {
            id: row.get(0)?,
            display_path: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn add_private(connection: &Connection, system: &SystemFolders, chosen: &Path) -> Result<()> {
    // The index holds true paths, so a link or another spelling must become one first.
    let real = fs::canonicalize(chosen)
        .map_err(|error| Error::new(Error::from(error).code, "That folder could not be opened."))?;
    if !real.is_dir() {
        return Err(Error::invalid("Choose a folder, not a file."));
    }
    if real.to_str().is_none() {
        return Err(Error::invalid(
            "That folder's name has characters Nearfold cannot use.",
        ));
    }
    let path = platform::display_path(&real);
    if private_folders(connection)?
        .iter()
        .any(|known| platform::compare_key(&known.display_path) == platform::compare_key(&path))
    {
        return Err(Error::invalid("That folder is already on the list."));
    }
    connection.execute("INSERT INTO private_folders (path) VALUES (?1)", [path])?;
    forget_hidden(connection, system)
}

pub fn remove_private(connection: &Connection, id: i64) -> Result<()> {
    match connection.execute("DELETE FROM private_folders WHERE id = ?1", [id])? {
        0 => Err(Error::new(
            ErrorCode::NotFound,
            "That folder is no longer on the list.",
        )),
        _ => Ok(()),
    }
}

/// Forgets former places that the skip rules hide now, so that a new rule leaves no names behind, and opened
/// files that recent files leaves out.
pub fn forget_hidden(connection: &Connection, system: &SystemFolders) -> Result<()> {
    let skipped = skipped(connection, system)?;
    // Windows marks hidden files in another way, which is not known any more for a file that is gone.
    let by_dot = cfg!(unix) && settings::is_on(connection, settings::SKIP_HIDDEN)?;
    let roots: HashMap<i64, String> = connection
        .prepare_cached("SELECT id, path FROM scan_roots")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    trail::forget(connection, |root_id: i64, folder: &str, name: &str| {
        by_dot
            && folder
                .split('/')
                .chain([name])
                .any(|part| part.starts_with('.'))
            || !skipped.allows(&File {
                root_id,
                root: roots.get(&root_id).cloned().unwrap_or_default(),
                folder: folder.to_owned(),
                name: name.to_owned(),
                ..File::default()
            })
    })?;
    let rules = rules(connection, system)?;
    let opened: Vec<(i64, File)> = connection
        .prepare_cached(
            "SELECT f.id, d.root_id, r.path, d.rel_path, f.name FROM opened_files o
             JOIN files f ON f.id = o.file_id JOIN directories d ON d.id = f.dir_id
             JOIN scan_roots r ON r.id = d.root_id",
        )?
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                File {
                    root_id: row.get(1)?,
                    root: row.get(2)?,
                    folder: row.get(3)?,
                    name: row.get(4)?,
                    ..File::default()
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (file, place) in opened {
        if !rules.allows(&place) {
            connection.execute("DELETE FROM opened_files WHERE file_id = ?1", [file])?;
        }
    }
    Ok(())
}

/// Call it after each finished scan.
pub fn after_scan(connection: &Connection, system: &SystemFolders) -> Result<()> {
    if settings::is_on(connection, settings::REMEMBER_MOVED)? {
        trail::tidy(connection, platform::now_ns(), TRAIL_DAYS, TRAIL_ROWS)?;
    } else {
        forget_trail(connection)?;
    }
    forget_hidden(connection, system)?;
    connection.execute(
        "DELETE FROM rule_news WHERE noticed_ns < ?1 OR file_id IN
             (SELECT file_id FROM rule_news ORDER BY noticed_ns DESC LIMIT -1 OFFSET ?2)",
        (platform::now_ns() - NEWS_DAYS * DAY_NS, NEWS_ROWS),
    )?;
    // The last scan of each folder stays, because it says what was skipped.
    connection.execute(
        "DELETE FROM scan_jobs WHERE origin = 'watch' AND finished_ns IS NOT NULL
             AND id NOT IN (SELECT max(id) FROM scan_jobs WHERE state = 'completed' GROUP BY root_id, kind)
             AND id NOT IN (SELECT id FROM scan_jobs WHERE origin = 'watch' ORDER BY id DESC LIMIT ?1)",
        [WATCH_SCANS],
    )?;
    Ok(())
}
