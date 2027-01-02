//! Headers, footers and page numbers: lines at the edge of a page that are the same on most pages.

use std::collections::{HashMap, HashSet};

/// Lines at the top and at the bottom of a page that can be a header or a footer.
const EDGE: usize = 2;
/// With fewer pages, nothing can be said about what repeats.
const PAGES: usize = 3;

/// For each page, which of its lines are left out. A line that repeats stays where it stands first, because it can
/// hold the name of the firm or the number of the contract. A page number is left out everywhere.
pub fn repeated(pages: &[(Option<i64>, &[String])]) -> Vec<HashSet<usize>> {
    let mut out = vec![HashSet::new(); pages.len()];
    if pages.len() < PAGES {
        return out;
    }
    let edges: Vec<Vec<usize>> = pages.iter().map(|(_, lines)| edge(lines)).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for ((number, lines), edge) in pages.iter().zip(&edges) {
        let keys: HashSet<String> = edge
            .iter()
            .flat_map(|at| keys(&lines[*at], *number))
            .collect();
        for key in keys {
            *counts.entry(key).or_default() += 1;
        }
    }
    // More than half of the pages, because left and right pages can differ and the first often has none.
    let most = |key: &String| counts[key] >= PAGES && counts[key] * 2 > pages.len();
    let mut seen = HashSet::new();
    for (page, ((number, lines), edge)) in pages.iter().zip(&edges).enumerate() {
        for at in edge {
            let Some(key) = keys(&lines[*at], *number).into_iter().find(most) else {
                continue;
            };
            if !seen.insert(key) || only_numbers(&lines[*at]) {
                out[page].insert(*at);
            }
        }
    }
    out
}

fn edge(lines: &[String]) -> Vec<usize> {
    let filled: Vec<usize> = (0..lines.len())
        .filter(|at| !lines[*at].trim().is_empty())
        .collect();
    let mut edge: Vec<usize> = filled.iter().copied().take(EDGE).collect();
    edge.extend(
        filled
            .iter()
            .copied()
            .rev()
            .take(EDGE)
            .filter(|at| !filled[..filled.len().min(EDGE)].contains(at)),
    );
    edge
}

/// The line as it is, and once for each number in it with that number counted from the page it is on. "Page 3 of 10"
/// on page 3 and "Page 4 of 10" on page 4 have a key in common. "Net pay 41,200" and "Net pay 39,800" do not.
fn keys(line: &str, page: Option<i64>) -> Vec<String> {
    let line = line.trim();
    let mut keys = vec![line.to_owned()];
    let Some(page) = page else { return keys };
    let mut at = 0;
    while let Some(start) = line[at..].find(|c: char| c.is_ascii_digit()) {
        let start = at + start;
        let end = line[start..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(line.len(), |length| start + length);
        if let Ok(number) = line[start..end].parse::<i64>()
            && counts_pages(&line[..start])
        {
            let away = number - page;
            keys.push(format!(
                "{}\u{1}{away}\u{1}{}",
                &line[..start],
                &line[end..]
            ));
        }
        at = end;
    }
    keys
}

/// Whether a number after this text can be that of the page. "Week 3" on page 3 is not.
fn counts_pages(before: &str) -> bool {
    let before = before.trim_end();
    let word = before
        .rsplit(|c: char| !in_word(c))
        .next()
        .unwrap_or_default();
    word.is_empty() || is_page_word(word)
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\u{900}'..='\u{963}')
}

fn is_page_word(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "page" | "p" | "pg" | "of" | "seite" | "von" | "पृष्ठ" | "पेज" | "का" | "से"
    )
}

/// "12", "- 12 -", "Page 3 of 10" and "पृष्ठ 3".
fn only_numbers(line: &str) -> bool {
    line.contains(|c: char| c.is_ascii_digit())
        && line
            .split(|c: char| !in_word(c))
            .filter(|word| !word.is_empty() && !word.bytes().all(|byte| byte.is_ascii_digit()))
            .all(is_page_word)
}
