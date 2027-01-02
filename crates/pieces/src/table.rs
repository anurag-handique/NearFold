//! Rows that say what their cells are: "Rent: 1,200" and not only "1,200".

/// The first rows, in which the names of the columns are looked for. A title may stand above them.
const TOP: usize = 5;
const LONGEST_NAME: usize = 40;

/// The names of the columns and the row they are in. `None` unless it is clear: a wrong name would be a wrong fact.
pub fn header(rows: &[&str]) -> Option<(usize, Vec<String>)> {
    let (at, names) = rows.iter().take(TOP).enumerate().find_map(|(at, row)| {
        let names: Vec<String> = row.split('\t').map(|name| name.trim().to_owned()).collect();
        let filled: Vec<&String> = names.iter().filter(|name| !name.is_empty()).collect();
        let is_name = |name: &&String| {
            name.chars().count() <= LONGEST_NAME
                && name.contains(char::is_alphabetic)
                && !is_value(name)
        };
        let different = filled
            .iter()
            .enumerate()
            .all(|(at, name)| !filled[..at].contains(name));
        (filled.len() >= 2 && filled.iter().all(is_name) && different).then_some((at, names))
    })?;
    // A list of names and towns has no such row, and its first line is not a header.
    let values = rows[at + 1..].iter().take(TOP).any(|row| {
        row.split('\t')
            .zip(&names)
            .any(|(cell, name)| !name.is_empty() && is_value(cell))
    });
    values.then_some((at, names))
}

/// Starts with a number, a sum or a date.
fn is_value(cell: &str) -> bool {
    let cell = cell
        .trim()
        .trim_start_matches(['-', '+', '(', '₹', '$', '€', '£', ' ']);
    let cell = cell
        .strip_prefix("Rs")
        .map_or(cell, |rest| rest.trim_start_matches(['.', ' ']));
    cell.starts_with(|c: char| c.is_numeric())
}

/// The row with the name of its column before each cell. `None` if it does not fit the header.
pub fn named(row: &str, names: &[String]) -> Option<String> {
    let cells: Vec<&str> = row.split('\t').map(str::trim).collect();
    if cells.len() > names.len()
        || cells
            .iter()
            .zip(names)
            .any(|(cell, name)| !cell.is_empty() && name.is_empty())
    {
        return None;
    }
    let named: Vec<String> = cells
        .iter()
        .zip(names)
        .filter(|(cell, _)| !cell.is_empty())
        .map(|(cell, name)| format!("{}: {cell}", name.trim_end_matches(':')))
        .collect();
    Some(named.join("; "))
}
