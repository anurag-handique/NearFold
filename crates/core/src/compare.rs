//! Compares the text of two documents, as it was read into the index. Layout and pictures are not compared.

use crate::error::Result;
use crate::search;
use crate::texts;
use crate::types::{
    CompareOptions, CompareRow, CompareSide, Comparison, Place, PlaceKind, TextPart,
};
use rusqlite::{Connection, OptionalExtension};
use std::collections::HashMap;

/// Rows given to the interface, and the most text in them.
const MAX_ROWS: usize = 20_000;
const MAX_TEXT: usize = 4 * 1024 * 1024;
/// Unchanged pieces kept around a change when there is too much to give all of it.
const AROUND: usize = 3;
/// Up to this many pairs of lines in one change, the lines that are alike are put beside each other.
const ALIKE: usize = 40_000;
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
    /// The index has its text.
    readable: bool,
}

pub fn load(connection: &Connection, file: i64) -> Result<Document> {
    let state = texts::state_of(connection, file)?;
    let Some(state) = state.filter(|state| state.problem.is_none()) else {
        return Ok(Document {
            pieces: Vec::new(),
            partial: false,
            readable: false,
        });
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
        readable: true,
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

/// Runs of letters and digits, runs of space, and every other sign by itself.
fn tokens(text: &str) -> Vec<&str> {
    let kind = |letter: char| match letter {
        _ if letter.is_alphanumeric() => 1,
        _ if letter.is_whitespace() => 2,
        _ => 0,
    };
    let mut found = Vec::new();
    let (mut start, mut before) = (0, None);
    for (at, letter) in text.char_indices() {
        let now = kind(letter);
        if before.is_some_and(|before| before != now || now == 0) {
            found.push(&text[start..at]);
            start = at;
        }
        before = Some(now);
    }
    if start < text.len() {
        found.push(&text[start..]);
    }
    found
}

fn blank(token: &str) -> bool {
    token.chars().all(char::is_whitespace)
}

/// A token as it is compared.
fn plain(token: &str, options: CompareOptions) -> String {
    if options.ignore_space && blank(token) {
        " ".to_owned()
    } else if options.ignore_case {
        token.to_lowercase()
    } else {
        token.to_owned()
    }
}

/// Marks what differs. Without much in common, marking small parts would only confuse.
fn mark(one: &str, other: &str, options: CompareOptions) -> (Vec<TextPart>, Vec<TextPart>) {
    let (left, right) = (tokens(one), tokens(other));
    let keys =
        |side: &[&str]| -> Vec<String> { side.iter().map(|token| plain(token, options)).collect() };
    let (a, b) = (keys(&left), keys(&right));
    let mut same = (vec![false; left.len()], vec![false; right.len()]);
    // What both start and end with needs no table.
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..]
        .iter()
        .rev()
        .zip(b[start..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    same.0[..start].fill(true);
    same.1[..start].fill(true);
    same.0[a.len() - end..].fill(true);
    same.1[b.len() - end..].fill(true);
    table(
        &a[start..a.len() - end],
        &b[start..b.len() - end],
        |x, y| {
            same.0[start + x] = true;
            same.1[start + y] = true;
        },
    );
    let count = |side: &[&str], same: &[bool], all: bool| -> usize {
        side.iter()
            .zip(same)
            .filter(|(token, same)| !blank(token) && (all || **same))
            .map(|(token, _)| token.chars().count())
            .sum()
    };
    let much = 3 * count(&left, &same.0, false)
        >= count(&left, &same.0, true).max(count(&right, &same.1, true));
    (
        parts(&left, &hits(&left, &same.0, much)),
        parts(&right, &hits(&right, &same.1, much)),
    )
}

/// Which tokens to mark. A mark neither starts nor ends with a space, and when it holds words, not with
/// the comma or semicolon that only sets them apart either.
fn hits(side: &[&str], same: &[bool], much: bool) -> Vec<bool> {
    let mut hit: Vec<bool> = same.iter().map(|same| much && !same).collect();
    // A space between two words that differ belongs to them.
    for at in 1..side.len().saturating_sub(1) {
        if blank(side[at]) && hit[at - 1] && !same[at + 1] {
            hit[at] = much;
        }
    }
    let mut start = 0;
    while start < side.len() {
        if !hit[start] {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < side.len() && hit[end] {
            end += 1;
        }
        let words = side[start..end]
            .iter()
            .any(|token| token.chars().any(char::is_alphanumeric));
        let edge = |token: &str| blank(token) || (words && matches!(token, "," | ";"));
        let (mut from, mut to) = (start, end);
        while from < to && edge(side[from]) {
            hit[from] = false;
            from += 1;
        }
        while to > from && edge(side[to - 1]) {
            to -= 1;
            hit[to] = false;
        }
        start = end;
    }
    hit
}

fn parts(side: &[&str], hit: &[bool]) -> Vec<TextPart> {
    let mut parts: Vec<TextPart> = Vec::new();
    for (token, &hit) in side.iter().zip(hit) {
        match parts.last_mut() {
            Some(last) if last.hit == hit => last.text.push_str(token),
            _ => parts.push(TextPart {
                text: (*token).to_owned(),
                hit,
            }),
        }
    }
    parts
}
/// How alike two lines are, from 0 to 100, by the words and signs they both have.
fn alike(one: &HashMap<String, usize>, other: &HashMap<String, usize>) -> u32 {
    let size = |words: &HashMap<String, usize>| words.values().sum::<usize>();
    let both: usize = one
        .iter()
        .map(|(word, count)| other.get(word).map_or(0, |there| *count.min(there)))
        .sum();
    (200 * both / (size(one) + size(other)).max(1)) as u32
}

/// Which lines of one change stand beside each other. Lines that are alike are paired first, and what is
/// between them is paired in order.
fn beside(
    one: &[Piece],
    other: &[Piece],
    options: CompareOptions,
) -> Vec<(Option<usize>, Option<usize>)> {
    let mut anchors = Vec::new();
    let (m, n) = (one.len(), other.len());
    if m > 0 && n > 0 && m.saturating_mul(n) <= ALIKE {
        let words = |pieces: &[Piece]| -> Vec<HashMap<String, usize>> {
            pieces
                .iter()
                .map(|piece| {
                    let mut words = HashMap::new();
                    for token in tokens(&piece.text)
                        .into_iter()
                        .filter(|token| !blank(token))
                    {
                        *words.entry(plain(token, options)).or_default() += 1;
                    }
                    words
                })
                .collect()
        };
        let (a, b) = (words(one), words(other));
        let width = n + 1;
        let mut score = vec![0_u32; m * n];
        let mut best = vec![0_u32; (m + 1) * width];
        for x in (0..m).rev() {
            for y in (0..n).rev() {
                score[x * n + y] = alike(&a[x], &b[y]);
                let pair = match score[x * n + y] {
                    likeness if likeness >= 50 => likeness + best[(x + 1) * width + y + 1],
                    _ => 0,
                };
                best[x * width + y] = pair
                    .max(best[(x + 1) * width + y])
                    .max(best[x * width + y + 1]);
            }
        }
        let (mut x, mut y) = (0, 0);
        while x < m && y < n {
            let likeness = score[x * n + y];
            if likeness >= 50 && best[x * width + y] == likeness + best[(x + 1) * width + y + 1] {
                anchors.push((x, y));
                x += 1;
                y += 1;
            } else if best[x * width + y] == best[(x + 1) * width + y] {
                x += 1;
            } else {
                y += 1;
            }
        }
    }
    anchors.push((m, n));
    let mut rows = Vec::new();
    let (mut x, mut y) = (0, 0);
    for (next_x, next_y) in anchors {
        for at in 0..(next_x - x).max(next_y - y) {
            rows.push((
                (x + at < next_x).then_some(x + at),
                (y + at < next_y).then_some(y + at),
            ));
        }
        if next_x < m && next_y < n {
            rows.push((Some(next_x), Some(next_y)));
        }
        (x, y) = (next_x + 1, next_y + 1);
    }
    rows
}

/// The attributes of every tag that opens and ends on this line, in one order.
fn ordered(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('<') {
        let (before, tag) = rest.split_at(open);
        out.push_str(before);
        let (mut quote, mut depth, mut end) = (None, 0_i32, None);
        let mut words = vec![String::new()];
        for (at, letter) in tag.char_indices().skip(1) {
            match letter {
                _ if quote == Some(letter) => quote = None,
                '"' | '\'' | '`' if quote.is_none() => quote = Some(letter),
                '{' if quote.is_none() => depth += 1,
                '}' if quote.is_none() => depth -= 1,
                '>' if quote.is_none() && depth <= 0 => {
                    end = Some(at);
                    break;
                }
                _ if letter.is_whitespace() && quote.is_none() && depth <= 0 => {
                    words.push(String::new());
                    continue;
                }
                _ => {}
            }
            if let Some(word) = words.last_mut() {
                word.push(letter);
            }
        }
        let named = tag[1..].starts_with(|letter: char| letter.is_ascii_alphabetic());
        let Some(end) = end.filter(|_| named) else {
            out.push('<');
            rest = &tag[1..];
            continue;
        };
        words.retain(|word| !word.is_empty());
        let closed = words.last().is_some_and(|word| word.ends_with('/'));
        if let Some(last) = words.last_mut().filter(|_| closed) {
            last.pop();
        }
        words.retain(|word| !word.is_empty());
        if words.len() > 1 {
            words[1..].sort();
        }
        out.push('<');
        out.push_str(&words.join(" "));
        out.push_str(if closed { "/>" } else { ">" });
        rest = &tag[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A line as it is compared: what does not count is taken out.
fn key(text: &str, options: CompareOptions) -> String {
    let mut key = if options.ignore_attribute_order {
        ordered(text)
    } else {
        text.to_owned()
    };
    if options.ignore_space {
        key.retain(|letter| !letter.is_whitespace());
    }
    if options.ignore_case {
        key = key.to_lowercase();
    }
    key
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
fn number(pieces: &[Piece], known: &mut HashMap<String, u32>, options: CompareOptions) -> Vec<u32> {
    pieces
        .iter()
        .map(|piece| {
            let next = known.len() as u32;
            *known.entry(key(&piece.text, options)).or_insert(next)
        })
        .collect()
}

pub struct Changes {
    pub count: i64,
    pub rows: Vec<CompareRow>,
    /// There is more than was put in the rows.
    pub cut: bool,
}

/// Every change with the text around it. All of the text, unless there is too much of it: then only a
/// little around each change.
pub fn compare(one: &Document, other: &Document, options: CompareOptions) -> Changes {
    let all = rows(one, other, options, None);
    if all.cut {
        rows(one, other, options, Some(AROUND))
    } else {
        all
    }
}

fn rows(
    one: &Document,
    other: &Document,
    options: CompareOptions,
    around: Option<usize>,
) -> Changes {
    let mut known = HashMap::new();
    let left = number(&one.pieces, &mut known, options);
    let right = number(&other.pieces, &mut known, options);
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
            let after = if list.count > 0 {
                around.unwrap_or(0)
            } else {
                0
            };
            let hidden = around.map_or(0, |around| run.len().saturating_sub(after + around));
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
            let (x, y) = (&one.pieces[a..next_a], &other.pieces[b..next_b]);
            for (at_x, at_y) in beside(x, y, options) {
                let row = match (at_x.map(|at| &x[at]), at_y.map(|at| &y[at])) {
                    (Some(x), Some(y)) => {
                        let (old, new) = mark(&x.text, &y.text, options);
                        (Some(side(x, Some(old))), Some(side(y, Some(new))))
                    }
                    (x, y) => (x.map(|x| side(x, None)), y.map(|y| side(y, None))),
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
        let shown = around.unwrap_or(run.len()).min(run.len());
        for &(x, y) in run.iter().take(shown) {
            add(&mut list, same(x, y));
        }
        if run.len() > shown {
            add(&mut list, gap(run.len() - shown));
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
        unread: documents.iter().any(|document| !document.readable),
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
            readable: true,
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

    fn compared(one: &Document, other: &Document) -> Changes {
        compare(one, other, CompareOptions::default())
    }

    #[test]
    fn changes_are_shown_side_by_side_with_a_little_around_them() {
        let one = "1 Goal\nBuild a tool.\na\nb\nc\nThe work ends in February.\n3 Budget\nNo paid services.";
        let other = "1 Goal\nBuild a tool.\na\nb\nc\nThe work ends in March.\n3 Budget\nNo paid services.\n4 Risks";
        let changes = compared(&lines(one), &lines(other));
        assert_eq!(changes.count, 2);
        assert_eq!(
            shown(&changes),
            [
                "1 Goal | 1 Goal",
                "Build a tool. | Build a tool.",
                "a | a",
                "b | b",
                "c | c",
                "1 The work ends in [February]. | The work ends in [March].",
                "3 Budget | 3 Budget",
                "No paid services. | No paid services.",
                "2 - | 4 Risks",
            ]
        );
        let changed = &changes.rows[5];
        assert_eq!(changed.left.as_ref().unwrap().place.number, Some(6));
        assert!(!changes.cut);
    }

    #[test]
    fn the_same_text_has_no_changes_and_other_line_breaks_on_a_page_are_none() {
        let one = "The rent is due in March. It is paid\nby bank transfer, not in cash.";
        let other = "The rent is due\nin March. It is paid by bank\ntransfer, not in cash.";
        let page = |text| document(PlaceKind::Page, text);
        let changes = compared(&page(one), &page(other));
        assert_eq!((changes.count, changes.rows.len()), (0, 0));
        assert_eq!(compared(&page(""), &page("")).count, 0);
        assert_eq!(shown(&compared(&page(""), &page("New."))), ["1 - | New."]);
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
        let changes = compared(&lines(&text(9_999)), &lines(&text(20_001)));
        assert_eq!(changes.count, 2);
    }

    #[test]
    fn nothing_in_common_ends_quickly_and_is_cut() {
        let text =
            |word: &str| -> String { (0..100_000).map(|at| format!("{word} {at}\n")).collect() };
        let changes = compared(&lines(&text("old")), &lines(&text("new")));
        assert_eq!(changes.count, 1);
        assert!(changes.cut && changes.rows.len() <= MAX_ROWS);
        // Every line many times over gives nothing to split at.
        let mixed = |step: usize| -> String {
            (0..50_000)
                .map(|at| format!("{}\n", at * step % 7))
                .collect()
        };
        let started = std::time::Instant::now();
        assert!(compared(&lines(&mixed(3)), &lines(&mixed(5))).count > 0);
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn a_removed_block_does_not_shift_what_follows() {
        let one = "a\nfirst removed\nsecond removed\n<title>Admin panel</title>\nz";
        let other = "a\n<title>Admin Panel 2</title>\nz";
        let changes = compared(&lines(one), &lines(other));
        assert_eq!(changes.count, 1);
        assert_eq!(
            shown(&changes),
            [
                "a | a",
                "1 first removed | -",
                "1 second removed | -",
                "1 <title>Admin [panel]</title> | <title>Admin [Panel 2]</title>",
                "z | z",
            ]
        );
    }

    #[test]
    fn only_the_part_that_differs_is_marked() {
        let one = "<link rel=\"icon\" href=\"/assets/favicon-4f2a9c.svg\" />";
        let other = "<link rel=\"icon\" href=\"/assets/favicon-b81d03.svg\" />";
        let changes = compared(&lines(one), &lines(other));
        assert_eq!(changes.count, 1);
        let marked = |side: &Option<CompareSide>| -> Vec<String> {
            let parts = side.as_ref().into_iter().flat_map(|side| &side.text);
            parts
                .filter(|part| part.hit)
                .map(|part| part.text.clone())
                .collect()
        };
        assert_eq!(marked(&changes.rows[0].left), ["4f2a9c"]);
        assert_eq!(marked(&changes.rows[0].right), ["b81d03"]);
    }

    #[test]
    fn what_is_ignored_is_no_change() {
        let count =
            |one: &str, other: &str, options| compare(&lines(one), &lines(other), options).count;
        let none = CompareOptions::default();
        let space = CompareOptions {
            ignore_space: true,
            ..none
        };
        let case = CompareOptions {
            ignore_case: true,
            ..none
        };
        let order = CompareOptions {
            ignore_attribute_order: true,
            ..none
        };
        assert_eq!(count("a  =  1\r\n\r\n", "a  =  1", none), 0);
        assert_eq!(
            (count("a = 1", "a=1", none), count("a = 1", "a=1", space)),
            (1, 0)
        );
        assert_eq!(
            (count("Title", "title", none), count("Title", "title", case)),
            (1, 0)
        );
        let one = "<img src=\"a.png\" alt=\"A > B\" onClick={() => go(1)}/>";
        let other = "<img alt=\"A > B\" onClick={() => go(1)} src=\"a.png\" />";
        assert_eq!((count(one, other, none), count(one, other, order)), (1, 0));
        assert_eq!(count("if (a < b) { x }", "if (a < b) { y }", order), 1);
    }

    #[test]
    fn a_document_too_long_to_give_whole_keeps_a_little_around_each_change() {
        let text = |word: &str| -> String {
            (0..30_000)
                .map(|at| {
                    if at == 15_000 {
                        format!("{word}\n")
                    } else {
                        format!("line {at}\n")
                    }
                })
                .collect()
        };
        let changes = compared(&lines(&text("old")), &lines(&text("new")));
        assert_eq!(
            (changes.count, changes.rows.len(), changes.cut),
            (1, 9, false)
        );
        assert_eq!(changes.rows[0].skipped, 14_997);
    }

    #[test]
    fn a_rewritten_line_beside_a_removed_one_is_one_changed_row() {
        let one = "schema\nfloor: { type: Number },\narea: { type: String },\nend";
        let other = "schema\narea: { type: String, required: true },\nend";
        let changes = compared(&lines(one), &lines(other));
        assert_eq!(changes.count, 1);
        assert_eq!(
            shown(&changes),
            [
                "schema | schema",
                "1 floor: { type: Number }, | -",
                "1 area: { type: String }, | area: { type: String, [required: true] },",
                "end | end",
            ]
        );
        let marked = &changes.rows[2].right.as_ref().unwrap().text;
        assert!(
            marked
                .iter()
                .any(|part| part.hit && part.text == "required: true")
        );
    }
}
