use crate::Result;
use rusqlite::Connection;

pub(crate) struct Root {
    pub id: i64,
    pub path: String,
    pub status: String,
    pub last_scan_ns: Option<i64>,
}

/// The approved folders. Adding a folder inside another is refused by the app; if it happened all the
/// same, only the outer one counts, as in the storage overview.
pub(crate) fn outer(connection: &Connection) -> Result<Vec<Root>> {
    let mut roots = connection
        .prepare_cached("SELECT id, path, status, last_scan_ns FROM scan_roots ORDER BY id")?
        .query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                path: row.get(1)?,
                status: row.get(2)?,
                last_scan_ns: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let paths: Vec<String> = roots.iter().map(|root| root.path.clone()).collect();
    roots.retain(|root| !paths.iter().any(|other| is_inside(&root.path, other)));
    Ok(roots)
}

/// The numbers as a list for `IN (...)`. They are numbers from the database, so no text gets into SQL.
pub(crate) fn id_list(roots: &[Root]) -> String {
    roots
        .iter()
        .map(|root| root.id.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn is_inside(path: &str, folder: &str) -> bool {
    let normal = |text: &str| {
        let text = text.trim_end_matches(['/', '\\']);
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text.to_owned()
        }
    };
    let (path, folder) = (normal(path), normal(folder));
    path.strip_prefix(&folder)
        .is_some_and(|rest| rest.starts_with(std::path::MAIN_SEPARATOR))
}

/// A folder as it is shown: the approved folder, then the names below it with the system's separator.
pub(crate) fn display(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        return root.to_owned();
    }
    let separator = std::path::MAIN_SEPARATOR;
    format!(
        "{}{separator}{}",
        root.trim_end_matches(separator),
        relative.replace('/', &separator.to_string())
    )
}

/// The last name of a path.
pub(crate) fn last_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}
