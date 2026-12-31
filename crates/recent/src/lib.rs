//! Recent and often used files (SRC-08). This crate reads no file and no database: the app passes what the
//! index holds, and gets back what to show.
//!
//! "Opened" is only known for files opened from Nearfold, and only if the app records it. The date on which
//! the system says a file was last read is never used: virus scanners and backups change it.

use std::collections::HashMap;

const SECOND: i64 = 1_000_000_000;
const DAY: i64 = 24 * 3600;
/// Dates before 1980 are what copying tools and old archives leave behind, not use.
const EARLIEST_NS: i64 = 315_532_800 * SECOND;
/// A date further ahead than this is wrong.
const AHEAD_NS: i64 = 5 * 60 * SECOND;

/// The query for the files to pass to [`recent`], for the index as it is now.
pub const CANDIDATES_SQL: &str = include_str!("../candidates.sql");

/// One file, as the index knows it.
#[derive(Debug, Clone, Default)]
pub struct File {
    pub id: i64,
    pub root_id: i64,
    /// The approved folder, `scan_roots.path`.
    pub root: String,
    /// The folder of the file inside it, `directories.rel_path`; empty for the approved folder itself.
    pub folder: String,
    pub name: String,
    pub modified_ns: Option<i64>,
    pub created_ns: Option<i64>,
    /// When it was last opened from Nearfold.
    pub opened_ns: Option<i64>,
    /// How often it was opened from Nearfold.
    pub opens: u32,
}

/// A skip rule, as `exclusions` stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ignore {
    /// One file or folder, by its full path.
    Path(String),
    /// Every folder with this name inside an approved folder.
    FolderName(String),
    /// Every file of this type, without the dot.
    Extension(String),
}

/// What must never be shown.
#[derive(Debug, Clone)]
pub struct Rules {
    /// Windows paths: either slash separates, and capitals do not matter.
    windows: bool,
    ignored: Vec<(Option<i64>, Rule)>,
    private: Vec<Vec<String>>,
}

#[derive(Debug, Clone)]
enum Rule {
    Path(Vec<String>),
    FolderName(String),
    Extension(String),
}

impl Rules {
    /// Rules for the system this was built for.
    pub fn new() -> Self {
        Self::for_system(cfg!(windows))
    }

    pub fn for_system(windows: bool) -> Self {
        Self {
            windows,
            ignored: Vec::new(),
            private: Vec::new(),
        }
    }

    /// `root_id` limits the rule to one approved folder.
    pub fn ignore(&mut self, root_id: Option<i64>, rule: Ignore) {
        let rule = match rule {
            Ignore::Path(path) => Rule::Path(self.parts(&path)),
            Ignore::FolderName(name) => Rule::FolderName(self.key(&name)),
            Ignore::Extension(extension) => {
                Rule::Extension(extension.trim_start_matches('.').to_lowercase())
            }
        };
        self.ignored.push((root_id, rule));
    }

    /// A folder or file, by its full path, that the person wants left out of these lists.
    pub fn private(&mut self, path: &str) {
        if !path.trim().is_empty() {
            let parts = self.parts(path);
            self.private.push(parts);
        }
    }

    pub fn allows(&self, file: &File) -> bool {
        let folders = self.parts(&file.folder);
        let mut path = self.parts(&file.root);
        path.extend(folders.iter().cloned());
        path.push(self.key(&file.name));
        if self.private.iter().any(|private| path.starts_with(private)) {
            return false;
        }
        let extension = file
            .name
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map(|(_, extension)| extension.to_lowercase());
        !self.ignored.iter().any(|(root_id, rule)| {
            root_id.is_none_or(|id| id == file.root_id)
                && match rule {
                    Rule::Path(ignored) => !ignored.is_empty() && path.starts_with(ignored),
                    Rule::FolderName(name) => folders.contains(name),
                    Rule::Extension(ignored) => extension.as_ref() == Some(ignored),
                }
        })
    }

    fn key(&self, name: &str) -> String {
        if self.windows {
            name.to_lowercase()
        } else {
            name.to_owned()
        }
    }

    fn parts(&self, path: &str) -> Vec<String> {
        path.split(|c| c == '/' || self.windows && c == '\\')
            .filter(|part| !part.is_empty() && *part != ".")
            .map(|part| self.key(part))
            .collect()
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::new()
    }
}

/// What happened to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Opened from Nearfold.
    Opened,
    /// Arrived in its folder: made, copied or downloaded after it was last written.
    Added,
    Changed,
}

/// By the local calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Period {
    Today,
    Yesterday,
    /// The five days before yesterday.
    PastWeek,
    Earlier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub id: i64,
    pub kind: Kind,
    pub at_ns: i64,
}

/// More files of one folder than are shown, such as after copying a whole folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct More {
    pub root_id: i64,
    pub folder: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub period: Period,
    /// Newest first.
    pub items: Vec<Item>,
    pub more: Vec<More>,
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub now_ns: i64,
    /// Local time minus UTC now, in seconds.
    pub offset: i32,
    /// Nothing older is listed.
    pub days: u16,
    /// Items in all groups together.
    pub limit: usize,
    /// Files of one folder shown in one period before the rest are only counted. Opened files always show.
    pub per_folder: u32,
}

impl Options {
    pub fn new(now_ns: i64, offset: i32) -> Self {
        Self {
            now_ns,
            offset,
            days: 30,
            limit: 100,
            per_folder: 5,
        }
    }

    fn oldest_ns(&self) -> i64 {
        self.now_ns
            .saturating_sub(i64::from(self.days) * DAY * SECOND)
    }

    fn reliable(&self, at: Option<i64>) -> Option<i64> {
        at.filter(|at| *at >= EARLIEST_NS && *at <= self.now_ns.saturating_add(AHEAD_NS))
    }

    fn day(&self, at_ns: i64) -> i64 {
        (at_ns.div_euclid(SECOND) + i64::from(self.offset)).div_euclid(DAY)
    }

    fn period(&self, at_ns: i64) -> Period {
        match self.day(self.now_ns) - self.day(at_ns) {
            ..=0 => Period::Today,
            1 => Period::Yesterday,
            2..=6 => Period::PastWeek,
            _ => Period::Earlier,
        }
    }

    /// The latest thing that happened to the file, by dates that can be believed.
    fn latest(&self, file: &File) -> Option<Item> {
        let changed = self.reliable(file.modified_ns);
        let added = self
            .reliable(file.created_ns)
            .filter(|added| changed.is_none_or(|changed| *added > changed));
        let written = added
            .map(|at| (Kind::Added, at))
            .or_else(|| changed.map(|at| (Kind::Changed, at)));
        let opened = self.reliable(file.opened_ns).map(|at| (Kind::Opened, at));
        // What the person did counts when both are as new.
        let (kind, at_ns) = match (opened, written) {
            (Some(opened), Some(written)) if written.1 > opened.1 => written,
            (Some(opened), _) => opened,
            (None, written) => written?,
        };
        (at_ns >= self.oldest_ns()).then_some(Item {
            id: file.id,
            kind,
            at_ns,
        })
    }
}

/// Files that programs make for their own use.
fn is_clutter(name: &str) -> bool {
    name.starts_with("~$")
        || ["desktop.ini", "thumbs.db", ".ds_store"]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
}

/// Chooses the recent files, groups them by day and puts the newest first. Empty groups are left out.
pub fn recent(files: &[File], rules: &Rules, options: &Options) -> Vec<Group> {
    let mut found: Vec<(Item, &File)> = files
        .iter()
        .filter(|file| !is_clutter(&file.name) && rules.allows(file))
        .filter_map(|file| Some((options.latest(file)?, file)))
        .collect();
    found.sort_by(|(a, a_file), (b, b_file)| {
        b.at_ns
            .cmp(&a.at_ns)
            .then_with(|| a_file.name.cmp(&b_file.name))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut groups: Vec<Group> = Vec::new();
    let mut in_folder: HashMap<(Period, i64, &str), u32> = HashMap::new();
    let mut shown = 0;
    for (item, file) in found {
        // The offset can put a time of a few minutes ahead into tomorrow; it counts as today.
        let period = options.period(item.at_ns);
        let count = in_folder
            .entry((period, file.root_id, file.folder.as_str()))
            .or_default();
        let crowded = item.kind != Kind::Opened && *count >= options.per_folder;
        if !crowded && shown >= options.limit {
            break;
        }
        if groups.last().is_none_or(|group| group.period != period) {
            groups.push(Group {
                period,
                items: Vec::new(),
                more: Vec::new(),
            });
        }
        let Some(group) = groups.last_mut() else {
            break;
        };
        if crowded {
            match group
                .more
                .iter_mut()
                .find(|more| more.root_id == file.root_id && more.folder == file.folder)
            {
                Some(more) => more.count += 1,
                None => group.more.push(More {
                    root_id: file.root_id,
                    folder: file.folder.clone(),
                    count: 1,
                }),
            }
        } else {
            if item.kind != Kind::Opened {
                *count += 1;
            }
            group.items.push(item);
            shown += 1;
        }
    }
    groups
}

/// Files opened from Nearfold at least twice and still within `options.days`, the most opened first.
pub fn often(files: &[File], rules: &Rules, options: &Options) -> Vec<Item> {
    let mut found: Vec<(u32, Item)> = files
        .iter()
        .filter(|file| file.opens >= 2 && !is_clutter(&file.name) && rules.allows(file))
        .filter_map(|file| {
            let at_ns = options
                .reliable(file.opened_ns)
                .filter(|at| *at >= options.oldest_ns())?;
            let item = Item {
                id: file.id,
                kind: Kind::Opened,
                at_ns,
            };
            Some((file.opens, item))
        })
        .collect();
    found.sort_by(|(a_opens, a), (b_opens, b)| {
        b_opens
            .cmp(a_opens)
            .then_with(|| b.at_ns.cmp(&a.at_ns))
            .then_with(|| a.id.cmp(&b.id))
    });
    found.truncate(options.limit);
    found.into_iter().map(|(_, item)| item).collect()
}
