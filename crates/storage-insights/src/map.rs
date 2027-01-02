//! The space map: what one level of the index holds, largest first, each with its box. The same list is
//! the table and the order for the keyboard.

use crate::category::Category;
use crate::roots::{self, Root};
use crate::treemap::{self, Rect};
use crate::{DAY_NS, Error, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Files not changed for this long count as old, for the heat of a box.
const OLD_DAYS: i64 = 365;
/// The smallest box is drawn as one part in this many of all of them.
const LEAST_SHARE: u64 = 25;

/// What to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Level {
    /// Every kind of file, over all approved folders.
    Types,
    /// The approved folders.
    Folders,
    /// The folders and files in one folder, by the number of its row in `directories`.
    Folder(i64),
    /// The largest files of one kind.
    Type(Category),
}

/// What a box stands for, so that the app can open it. Only numbers from the index, never paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Target {
    Type(Category),
    Folder(i64),
    File(i64),
    /// Everything too small to have a box of its own.
    Rest,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub target: Target,
    pub label: String,
    pub files: i64,
    pub bytes: i64,
    /// Bytes in files not changed for a year. Old does not mean unused, and never safe to delete.
    pub old_bytes: i64,
    pub rect: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpaceMap {
    pub files: i64,
    pub bytes: i64,
    pub items: Vec<Item>,
}

/// The size a file has, as in the storage overview; not the space it takes on the disk.
/// `max_boxes` is at least 2: the largest ones, and one for the rest.
pub fn space_map(
    connection: &Connection,
    level: Level,
    width: f64,
    height: f64,
    max_boxes: usize,
    now_ns: i64,
) -> Result<SpaceMap> {
    space_map_from(connection, level, 0, width, height, max_boxes, now_ns)
}

/// As `space_map`, without the `skip` largest: what was in the box for the rest.
pub fn space_map_from(
    connection: &Connection,
    level: Level,
    skip: usize,
    width: f64,
    height: f64,
    max_boxes: usize,
    now_ns: i64,
) -> Result<SpaceMap> {
    // One moment, so that the parts add up.
    let moment = connection.unchecked_transaction()?;
    let approved = roots::outer(&moment)?;
    let old = now_ns.saturating_sub(OLD_DAYS * DAY_NS);
    let mut items = match level {
        Level::Types => types(&moment, &approved, old)?,
        Level::Folders => folders(&moment, &approved, old)?,
        Level::Folder(id) => folder(&moment, &approved, id, old)?,
        Level::Type(category) => of_type(&moment, &approved, category, old)?,
    };
    items.retain(|item| item.files > 0);
    items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.label.cmp(&b.label)));
    items.drain(..skip.min(items.len()));
    let files = items.iter().map(|item| item.files).sum();
    let bytes = items.iter().map(|item| item.bytes).sum();

    let shown = max_boxes.max(2);
    if items.len() > shown {
        let mut rest = Item::new(Target::Rest, "Everything else".into());
        for item in items.drain(shown - 1..) {
            rest.files += item.files;
            rest.bytes += item.bytes;
            rest.old_bytes += item.old_bytes;
        }
        items.push(rest);
    }
    let mut sizes: Vec<u64> = items.iter().map(|item| item.bytes.max(0) as u64).collect();
    // A very small box has no room for its name, so each is drawn as at least this share of the map. The
    // numbers stay as they are, and the app says that small boxes are drawn larger.
    let least = sizes.iter().sum::<u64>() / LEAST_SHARE;
    for size in sizes.iter_mut().filter(|size| **size > 0) {
        *size = (*size).max(least);
    }
    // The rest can be larger than all the others together, which would leave them no room. Its box is
    // then drawn smaller than it is: a quarter of the map at most. The numbers stay as they are.
    if items.last().is_some_and(|item| item.target == Target::Rest) {
        let last = sizes.len() - 1;
        let others: u64 = sizes[..last].iter().sum();
        sizes[last] = sizes[last].min(others / 3);
    }
    for (item, rect) in items.iter_mut().zip(treemap::layout(&sizes, width, height)) {
        item.rect = rect;
    }
    Ok(SpaceMap {
        files,
        bytes,
        items,
    })
}

impl Item {
    fn new(target: Target, label: String) -> Self {
        Self {
            target,
            label,
            files: 0,
            bytes: 0,
            old_bytes: 0,
            rect: None,
        }
    }
}

fn types(connection: &Connection, approved: &[Root], old: i64) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = Category::ALL
        .iter()
        .map(|&category| Item::new(Target::Type(category), category.name().into()))
        .collect();
    let mut select = connection.prepare(&format!(
        "SELECT f.ext, count(*), sum(f.size), sum(iif(f.modified_ns < ?1, f.size, 0))
         FROM files f JOIN directories d ON d.id = f.dir_id
         WHERE f.missing_ns IS NULL AND d.root_id IN ({})
         GROUP BY f.ext",
        roots::id_list(approved)
    ))?;
    let mut rows = select.query([old])?;
    while let Some(row) = rows.next()? {
        let category = Category::of(&row.get::<_, String>(0)?);
        if let Some(item) = items
            .iter_mut()
            .find(|item| item.target == Target::Type(category))
        {
            item.files += row.get::<_, i64>(1)?;
            item.bytes += row.get::<_, i64>(2)?;
            item.old_bytes += row.get::<_, i64>(3)?;
        }
    }
    Ok(items)
}

fn folders(connection: &Connection, approved: &[Root], old: i64) -> Result<Vec<Item>> {
    let mut sum = connection.prepare(
        "SELECT count(*), ifnull(sum(f.size), 0), ifnull(sum(iif(f.modified_ns < ?2, f.size, 0)), 0),
                (SELECT id FROM directories WHERE root_id = ?1 AND parent_id IS NULL)
         FROM files f JOIN directories d ON d.id = f.dir_id
         WHERE f.missing_ns IS NULL AND d.root_id = ?1",
    )?;
    let mut items = Vec::new();
    for root in approved {
        let item = sum.query_row((root.id, old), |row| {
            // A folder that was never scanned has no row, and nothing to show.
            let Some(top) = row.get::<_, Option<i64>>(3)? else {
                return Ok(None);
            };
            let mut item = Item::new(Target::Folder(top), root.path.clone());
            (item.files, item.bytes, item.old_bytes) = (row.get(0)?, row.get(1)?, row.get(2)?);
            Ok(Some(item))
        })?;
        items.extend(item);
    }
    Ok(items)
}

fn folder(connection: &Connection, approved: &[Root], id: i64, old: i64) -> Result<Vec<Item>> {
    let root: Option<i64> = connection
        .query_row(
            "SELECT root_id FROM directories WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?;
    if !root.is_some_and(|root| approved.iter().any(|approved| approved.id == root)) {
        return Err(Error::NotFound);
    }

    let mut items: HashMap<i64, Item> = connection
        .prepare_cached("SELECT id, rel_path FROM directories WHERE parent_id = ?1")?
        .query_map([id], |row| {
            let child: i64 = row.get(0)?;
            let path: String = row.get(1)?;
            let label = roots::last_name(&path).to_owned();
            Ok((child, Item::new(Target::Folder(child), label)))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut select = connection.prepare_cached(
        "WITH RECURSIVE tree(id, child) AS (
             SELECT id, id FROM directories WHERE parent_id = ?1
             UNION ALL
             SELECT d.id, tree.child FROM directories d JOIN tree ON d.parent_id = tree.id)
         SELECT tree.child, count(*), sum(f.size), sum(iif(f.modified_ns < ?2, f.size, 0))
         FROM tree JOIN files f ON f.dir_id = tree.id
         WHERE f.missing_ns IS NULL GROUP BY tree.child",
    )?;
    let mut rows = select.query((id, old))?;
    while let Some(row) = rows.next()? {
        if let Some(item) = items.get_mut(&row.get(0)?) {
            (item.files, item.bytes, item.old_bytes) = (row.get(1)?, row.get(2)?, row.get(3)?);
        }
    }

    let mut items: Vec<Item> = items.into_values().collect();
    let mut files = connection.prepare_cached(
        "SELECT id, name, size, iif(modified_ns < ?2, size, 0) FROM files
         WHERE dir_id = ?1 AND missing_ns IS NULL",
    )?;
    let files = files.query_map((id, old), file_item)?;
    for file in files {
        items.push(file?);
    }
    Ok(items)
}

fn of_type(
    connection: &Connection,
    approved: &[Root],
    category: Category,
    old: i64,
) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut select = connection.prepare(&format!(
        "SELECT f.id, f.name, f.size, iif(f.modified_ns < ?1, f.size, 0), f.ext
         FROM files f JOIN directories d ON d.id = f.dir_id
         WHERE f.missing_ns IS NULL AND d.root_id IN ({})",
        roots::id_list(approved)
    ))?;
    let mut rows = select.query([old])?;
    while let Some(row) = rows.next()? {
        if Category::of(&row.get::<_, String>(4)?) == category {
            items.push(file_item(row)?);
        }
    }
    Ok(items)
}

fn file_item(row: &rusqlite::Row) -> rusqlite::Result<Item> {
    let mut item = Item::new(Target::File(row.get(0)?), row.get(1)?);
    item.files = 1;
    item.bytes = row.get(2)?;
    item.old_bytes = row.get::<_, Option<i64>>(3)?.unwrap_or(0);
    Ok(item)
}
