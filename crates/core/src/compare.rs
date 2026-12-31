//! Compares the text of two documents, as it was read into the index. Layout and pictures are not compared.

use crate::error::{Error, ErrorCode, Result};
use crate::search;
use crate::texts;
use crate::types::{CompareRow, CompareSide, Comparison, Place, PlaceKind, TextPart};
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashMap;

/// Rows given to the interface, and the most text in them.
const MAX_ROWS: usize = 2000;
const MAX_TEXT: usize = 512 * 1024;
/// Unchanged pieces shown around a change.
const AROUND: usize = 2;
/// Letters in one piece.
const PIECE: usize = 1000;
/// Up to this many pairs are compared one by one. Larger parts are first split where both agree.
const TABLE: usize = 1_000_000;
/// Work after which the rest counts as changed, so that no pair of documents takes very long.
const EFFORT: usize = 60_000_000;

/// A sentence or a line.
struct Piece {
    passage: i64,
    place: Place,
    text: String,
}

pub struct Document {
    pieces: Vec<Piece>,
    partial: bool,
}

pub fn load(connection: &Connection, file: i64) -> Result<Document> {
    let state = texts::state_of(connection, file)?;
    let Some(state) = state.filter(|state| state.problem.is_none()) else {
        return Err(Error::new(
            ErrorCode::NotFound,
            "The text of one of these files is not in the index.",
        ));
    };
    let mut select = connection.prepare_cached(
        "SELECT id, kind, number, label, confidence, inside, text FROM passages WHERE file_id = ?1 ORDER BY id",
    )?;
    let mut rows = select.query([file])?;
    let mut pieces = Vec::new();
    while let Some(row) = rows.next()? {
        let place = texts::read_place(row, 1)?;
        split(
            row.get(0)?,
            &place,
            row.get_ref(6)?.as_str().unwrap_or_default(),
            &mut pieces,
        );
    }
    Ok(Document {
        pieces,
        partial: state.partial,
    })
}

/// Lines stay lines. Pages are split into sentences, because their lines break wherever the page ends.
fn split(passage: i64, place: &Place, text: &str, pieces: &mut Vec<Piece>) {
    let by_line = matches!(
        place.kind,
        PlaceKind::Lines | PlaceKind::Sheet | PlaceKind::Row
    );
    let whole;
    let lines: Vec<&str> = if by_line {
        text.split('\n').collect()
    } else {
        whole = text.split_whitespace().collect::<Vec<_>>().join(" ");
        vec![&whole]
    };
    for (at, line) in lines.into_iter().enumerate() {
        let mut place = place.clone();
        if place.kind == PlaceKind::Lines {
            place.number = place.number.map(|first| first + at as i64);
        }
        let mut rest = line.trim();
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(end_of_piece(rest, !by_line));
            pieces.push(Piece {
                passage,
                place: place.clone(),
                text: piece.trim_end().to_owned(),
            });
            rest = after.trim_start();
        }
    }
}

fn end_of_piece(text: &str, sentences: bool) -> usize {
    let mut space = None;
    let mut ended = false;
    for (letters, (at, letter)) in text.char_indices().enumerate() {
        if letter.is_whitespace() {
            if ended && sentences && letters >= 20 {
                return at;
            }
            space = Some(at);
        }
        if letters == PIECE {
            return space.unwrap_or(at);
        }
        ended = matches!(letter, '.' | '!' | '?' | '।');
        if matches!(letter, '。' | '！' | '？') && sentences {
            return at + letter.len_utf8();
        }
    }
    text.len()
}

/// Pairs of equal items, in order, that both lists have in common. Close to the most there can be.
fn matches(one: &[u32], other: &[u32]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut effort = 0;
    let mut open = vec![(0..one.len(), 0..other.len())];
    while let Some((mut a, mut b)) = open.pop() {
        while !a.is_empty() && !b.is_empty() && one[a.start] == other[b.start] {
            found.push((a.start, b.start));
            a.start += 1;
            b.start += 1;
        }
        while !a.is_empty() && !b.is_empty() && one[a.end - 1] == other[b.end - 1] {
            a.end -= 1;
            b.end -= 1;
            found.push((a.end, b.end));
        }
        if a.is_empty() || b.is_empty() || effort > EFFORT {
            continue;
        }
        if a.len().saturating_mul(b.len()) <= TABLE {
            effort += a.len() * b.len();
            table(&one[a.clone()], &other[b.clone()], |x, y| {
                found.push((a.start + x, b.start + y));
            });
            continue;
        }
        effort += a.len() + b.len();
        // Items that are there once on both sides are safe places to split at.
        let mut once: HashMap<u32, (usize, usize, usize, usize)> = HashMap::new();
        for at in a.clone() {
            let seen = once.entry(one[at]).or_default();
            (seen.0, seen.1) = (seen.0 + 1, at);
        }
        for at in b.clone() {
            if let Some(seen) = once.get_mut(&other[at]) {
                (seen.2, seen.3) = (seen.2 + 1, at);
            }
        }
        let mut anchors: Vec<(usize, usize)> = once
            .into_values()
            .filter(|seen| seen.0 == 1 && seen.2 == 1)
            .map(|seen| (seen.1, seen.3))
            .collect();
        anchors.sort_unstable();
        let anchors = rising(&anchors);
        if anchors.is_empty() {
            continue;
        }
        let (mut from_a, mut from_b) = (a.start, b.start);
        for (x, y) in anchors {
            found.push((x, y));
            open.push((from_a..x, from_b..y));
            (from_a, from_b) = (x + 1, y + 1);
        }
        open.push((from_a..a.end, from_b..b.end));
    }
    found.sort_unstable();
    found
}

/// The longest run of pairs, already sorted by the first number, in which the second rises as well.
fn rising(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; pairs.len()];
    for (at, pair) in pairs.iter().enumerate() {
        let place = ends.partition_point(|&end| pairs[end].1 < pair.1);
        if place > 0 {
            before[at] = ends[place - 1];
        }
        if place == ends.len() {
            ends.push(at);
        } else {
            ends[place] = at;
        }
    }
    let mut run = Vec::new();
    let mut at = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(pair) = pairs.get(at) {
        run.push(*pair);
        at = before[at];
    }
    run.reverse();
    run
}

/// The longest common part, by filling in a table.
fn table<T: PartialEq>(one: &[T], other: &[T], mut found: impl FnMut(usize, usize)) {
    let width = other.len() + 1;
    let mut best = vec![0_u32; (one.len() + 1) * width];
    for a in (0..one.len()).rev() {
        for b in (0..other.len()).rev() {
            best[a * width + b] = if one[a] == other[b] {
                best[(a + 1) * width + b + 1] + 1
            } else {
                best[(a + 1) * width + b].max(best[a * width + b + 1])
            };
        }
    }
    let (mut a, mut b) = (0, 0);
    while a < one.len() && b < other.len() {
        if one[a] == other[b] {
            found(a, b);
            a += 1;
            b += 1;
        } else if best[(a + 1) * width + b] >= best[a * width + b + 1] {
            a += 1;
        } else {
            b += 1;
        }
    }
}

fn plain(words: &[String]) -> Vec<&str> {
    words.iter().map(|word| word.trim_end()).collect()
}

/// Marks the words that differ. Without much in common, marking single words would only confuse.
fn mark(one: &str, other: &str) -> (Vec<TextPart>, Vec<TextPart>) {
    let words = |text: &str| -> Vec<String> {
        text.split_inclusive(char::is_whitespace)
            .map(str::to_owned)
            .collect()
    };
    let (left, right) = (words(one), words(other));
    let mut same = (vec![false; left.len()], vec![false; right.len()]);
    let mut count = 0;
    table(&plain(&left), &plain(&right), |a, b| {
        same.0[a] = true;
        same.1[b] = true;
        count += 1;
    });
    let much = 3 * count >= left.len().max(right.len());
    let parts = |words: Vec<String>, same: &[bool]| {
        let mut parts: Vec<TextPart> = Vec::new();
        for (word, same) in words.into_iter().zip(same) {
            let hit = much && !same;
            match parts.last_mut() {
                Some(last) if last.hit == hit => last.text.push_str(&word),
                _ => parts.push(TextPart { text: word, hit }),
            }
        }
        parts
    };
    (parts(left, &same.0), parts(right, &same.1))
}

fn side(piece: &Piece, text: Option<Vec<TextPart>>) -> CompareSide {
    CompareSide {
        passage_id: piece.passage,
        place: piece.place.clone(),
        text: text.unwrap_or_else(|| {
            vec![TextPart {
                text: piece.text.clone(),
                hit: false,
            }]
        }),
    }
}

/// Gives equal pieces the same number, in both documents.
fn number<'a>(pieces: &'a [Piece], known: &mut HashMap<&'a str, u32>) -> Vec<u32> {
    pieces
        .iter()
        .map(|piece| {
            let next = known.len() as u32;
            *known.entry(&piece.text).or_insert(next)
        })
        .collect()
}

pub struct Changes {
    pub count: i64,
    pub rows: Vec<CompareRow>,
    /// There is more than was put in the rows.
    pub cut: bool,
}

/// Every change, with a little of what is around it.
pub fn compare(one: &Document, other: &Document) -> Changes {
    let mut known = HashMap::new();
    let left = number(&one.pieces, &mut known);
    let right = number(&other.pieces, &mut known);
    let mut pairs = matches(&left, &right);
    // One pair past the end closes the last part.
    pairs.push((left.len(), right.len()));

    let mut list = Changes {
        count: 0,
        rows: Vec::new(),
        cut: false,
    };
    let mut text = 0;
    let mut add = |list: &mut Changes, row: CompareRow| {
        let length = |side: &Option<CompareSide>| {
            side.iter()
                .flat_map(|side| &side.text)
                .map(|part| part.text.len())
                .sum::<usize>()
        };
        text += length(&row.left) + length(&row.right);
        if list.rows.len() < MAX_ROWS && text < MAX_TEXT {
            list.rows.push(row);
        } else {
            list.cut = true;
        }
    };
    let same = |a: usize, b: usize| CompareRow {
        change: None,
        left: Some(side(&one.pieces[a], None)),
        right: Some(side(&other.pieces[b], None)),
        skipped: 0,
    };
    let (mut a, mut b) = (0, 0);
    // Equal pairs since the last change.
    let mut run: Vec<(usize, usize)> = Vec::new();
    for (next_a, next_b) in pairs {
        if next_a > a || next_b > b {
            // What follows the change before, a gap, and what leads up to this one.
            let after = if list.count > 0 { AROUND } else { 0 };
            let hidden = run.len().saturating_sub(after + AROUND);
            for (at, &(x, y)) in run.iter().enumerate() {
                if hidden == 0 || at < after || at >= after + hidden {
                    add(&mut list, same(x, y));
                } else if at == after {
                    add(&mut list, gap(hidden));
                }
            }
            run.clear();
            list.count += 1;
            let change = Some(list.count);
            for at in 0..(next_a - a).max(next_b - b) {
                let x = one.pieces[a..next_a].get(at);
                let y = other.pieces[b..next_b].get(at);
                let row = match (x, y) {
                    (Some(x), Some(y)) => {
                        let (old, new) = mark(&x.text, &y.text);
                        (Some(side(x, Some(old))), Some(side(y, Some(new))))
                    }
                    _ => (x.map(|x| side(x, None)), y.map(|y| side(y, None))),
                };
                add(
                    &mut list,
                    CompareRow {
                        change,
                        left: row.0,
                        right: row.1,
                        skipped: 0,
                    },
                );
                if list.cut {
                    break;
                }
            }
        }
        if next_a < left.len() && next_b < right.len() {
            run.push((next_a, next_b));
        }
        (a, b) = (next_a + 1, next_b + 1);
    }
    if list.count > 0 {
        for &(x, y) in run.iter().take(AROUND) {
            add(&mut list, same(x, y));
        }
        if run.len() > AROUND {
            add(&mut list, gap(run.len() - AROUND));
        }
    }
    list
}

fn gap(skipped: usize) -> CompareRow {
    CompareRow {
        change: None,
        left: None,
        right: None,
        skipped: skipped as i64,
    }
}

pub fn answer(
    connection: &Connection,
    files: [i64; 2],
    documents: &[Document; 2],
    changes: Changes,
) -> Result<Comparison> {
    let Changes { count, rows, cut } = changes;
    let mut file = connection.prepare_cached(search::ONE_FILE)?;
    let mut row = |id: i64| {
        file.query_row([id], search::read_row)
            .optional()?
            .ok_or_else(crate::opening::gone)
    };
    Ok(Comparison {
        left: row(files[0])?,
        right: row(files[1])?,
        changes: count,
        rows,
        cut,
        partial: documents.iter().any(|document| document.partial),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(kind: PlaceKind, text: &str) -> Document {
        let place = Place {
            kind,
            number: Some(1),
            label: None,
            confidence: None,
            inside: None,
        };
        let mut pieces = Vec::new();
        split(1, &place, text, &mut pieces);
        Document {
            pieces,
            partial: false,
        }
    }

    fn lines(text: &str) -> Document {
        document(PlaceKind::Lines, text)
    }

    /// One text line for each row: "2 old words | new words", with marks around what differs.
    fn shown(changes: &Changes) -> Vec<String> {
        let text = |side: &Option<CompareSide>| {
            side.as_ref().map_or("-".to_owned(), |side| {
                side.text
                    .iter()
                    .map(|part| {
                        if part.hit {
                            format!("[{}]", part.text.trim_end())
                        } else {
                            part.text.clone()
                        }
                    })
                    .collect()
            })
        };
        changes
            .rows
            .iter()
            .map(|row| {
                if row.skipped > 0 {
                    return format!("~{}", row.skipped);
                }
                let number = row.change.map(|at| format!("{at} ")).unwrap_or_default();
                format!("{number}{} | {}", text(&row.left), text(&row.right))
            })
            .collect()
    }

    #[test]
    fn changes_are_shown_side_by_side_with_a_little_around_them() {
        let one = "1 Goal\nBuild a tool.\na\nb\nc\nThe work ends in February.\n3 Budget\nNo paid services.";
        let other = "1 Goal\nBuild a tool.\na\nb\nc\nThe work ends in March.\n3 Budget\nNo paid services.\n4 Risks";
        let changes = compare(&lines(one), &lines(other));
        assert_eq!(changes.count, 2);
        assert_eq!(
            shown(&changes),
            [
                "~3",
                "b | b",
                "c | c",
                "1 The work ends in [February.] | The work ends in [March.]",
                "3 Budget | 3 Budget",
                "No paid services. | No paid services.",
                "2 - | 4 Risks",
            ]
        );
        let changed = &changes.rows[3];
        assert_eq!(changed.left.as_ref().unwrap().place.number, Some(6));
        assert!(!changes.cut);
    }

    #[test]
    fn the_same_text_has_no_changes_and_other_line_breaks_on_a_page_are_none() {
        let one = "The rent is due in March. It is paid\nby bank transfer, not in cash.";
        let other = "The rent is due\nin March. It is paid by bank\ntransfer, not in cash.";
        let page = |text| document(PlaceKind::Page, text);
        let changes = compare(&page(one), &page(other));
        assert_eq!((changes.count, changes.rows.len()), (0, 0));
        assert_eq!(compare(&page(""), &page("")).count, 0);
        assert_eq!(shown(&compare(&page(""), &page("New."))), ["1 - | New."]);
    }

    #[test]
    fn long_documents_are_split_where_they_agree() {
        let text = |changed: usize| -> String {
            (0..30_000)
                .map(|at| match at {
                    _ if at == changed => "changed here\n".to_owned(),
                    _ if at % 3 == 0 => "\u{2022} repeated\n".to_owned(),
                    _ => format!("line {at}\n"),
                })
                .collect()
        };
        let changes = compare(&lines(&text(9_999)), &lines(&text(20_001)));
        assert_eq!(changes.count, 2);
    }

    #[test]
    fn nothing_in_common_ends_quickly_and_is_cut() {
        let text =
            |word: &str| -> String { (0..100_000).map(|at| format!("{word} {at}\n")).collect() };
        let changes = compare(&lines(&text("old")), &lines(&text("new")));
        assert_eq!(changes.count, 1);
        assert!(changes.cut && changes.rows.len() <= MAX_ROWS);
        // Every line many times over gives nothing to split at.
        let mixed = |step: usize| -> String {
            (0..50_000)
                .map(|at| format!("{}\n", at * step % 7))
                .collect()
        };
        let started = std::time::Instant::now();
        assert!(compare(&lines(&mixed(3)), &lines(&mixed(5))).count > 0);
        assert!(started.elapsed().as_secs() < 5);
    }
}
