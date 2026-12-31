//! Documents with much of their wording in common. An estimate from a short print of each document's text,
//! so it is always shown as likely, with the reason. Files are never opened for it.

use crate::error::{Error, Result};
use crate::search;
use crate::types::{Page, SimilarFile, SimilarGroup};
use rusqlite::Connection;
use std::collections::{BTreeSet, HashMap, HashSet};

const PAGE: usize = 50;
/// Shown for one group. The rest is only counted.
const MEMBERS: usize = 50;
/// With fewer words, documents look alike by chance.
const MIN_WORDS: i64 = 30;
/// Hashes kept for each document. The estimate is then within about 5 of 100 most of the time.
const KEEP: usize = 128;
/// Two documents that share this much of their wording share one of their smallest hashes almost surely.
const LOOK_UP: usize = 16;
/// Documents with the same letterhead can share a hash without being alike.
const CROWD: usize = 64;
/// In hundredths.
const LIKELY: usize = 60;

/// Chinese, Japanese and Thai are written without spaces, so there each letter counts as a word.
fn stands_alone(letter: char) -> bool {
    matches!(letter, '\u{e00}'..='\u{e7f}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
}

/// Lower case, without spaces and the punctuation around words.
fn each_word<'a>(texts: impl Iterator<Item = &'a str>, mut word: impl FnMut(&str)) {
    let mut one = String::new();
    for piece in texts.flat_map(str::split_whitespace) {
        let piece = piece.trim_matches(|letter: char| letter.is_ascii_punctuation());
        one.clear();
        for letter in piece.chars() {
            if stands_alone(letter) {
                if !one.is_empty() {
                    word(&one);
                    one.clear();
                }
                word(letter.encode_utf8(&mut [0; 4]));
            } else {
                one.extend(letter.to_lowercase());
            }
        }
        if !one.is_empty() {
            word(&one);
        }
    }
}

/// Spreads the bits, so that the smallest results are a fair sample.
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

pub struct Print {
    words: i64,
    text_hash: [u8; 32],
    sketch: Vec<u8>,
}

pub fn print<'a>(texts: impl Iterator<Item = &'a str>) -> Print {
    let mut words = 0;
    let mut all = blake3::Hasher::new();
    let mut last = [0_u64; 3];
    let mut smallest = BTreeSet::new();
    each_word(texts, |word| {
        words += 1;
        all.update(word.as_bytes());
        all.update(b" ");
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in word.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        last = [last[1], last[2], mix(hash)];
        if words < 3 {
            return;
        }
        let three = last
            .iter()
            .fold(0_u64, |sum, word| mix(sum.wrapping_mul(31) ^ word));
        if smallest.len() < KEEP {
            smallest.insert(three);
        } else if smallest.last().is_some_and(|&most| three < most) && smallest.insert(three) {
            smallest.pop_last();
        }
    });
    Print {
        words,
        text_hash: *all.finalize().as_bytes(),
        sketch: smallest.into_iter().flat_map(u64::to_le_bytes).collect(),
    }
}

pub fn store(connection: &Connection, file: i64, print: &Print) -> Result<()> {
    connection
        .prepare_cached(
            "INSERT OR REPLACE INTO document_prints (file_id, words, text_hash, sketch)
             SELECT file_id, ?2, ?3, ?4 FROM documents WHERE file_id = ?1 AND problem IS NULL",
        )?
        .execute((file, print.words, print.text_hash, &print.sketch))?;
    Ok(())
}

/// Documents that were read before there were prints.
const WITHOUT: &str = "SELECT t.file_id FROM documents t
     WHERE t.problem IS NULL AND NOT EXISTS
         (SELECT 1 FROM document_prints p WHERE p.file_id = t.file_id)";

pub fn any_without(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(&format!("SELECT EXISTS ({WITHOUT})"), [], |row| row.get(0))?)
}

/// Makes the missing prints from the text in the index. False when it was asked to stop.
pub fn add_missing(connection: &Connection, may_continue: impl Fn() -> bool) -> Result<bool> {
    let files: Vec<i64> = connection
        .prepare(WITHOUT)?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for file in files {
        if !may_continue() {
            return Ok(false);
        }
        let texts: Vec<String> = connection
            .prepare_cached(
                "SELECT text FROM passages WHERE file_id = ?1 AND inside IS NULL ORDER BY id",
            )?
            .query_map([file], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        store(connection, file, &print(texts.iter().map(String::as_str)))?;
    }
    Ok(true)
}

/// One document, as it is compared.
pub struct Known {
    file: i64,
    name: String,
    modified_ms: Option<i64>,
    text_hash: Vec<u8>,
    sketch: Vec<u64>,
}

/// Every document with enough text, the oldest first. Exact copies count once: Duplicates lists them.
pub fn load(connection: &Connection) -> Result<Vec<Known>> {
    let mut select = connection.prepare_cached(
        "SELECT f.id, f.name, p.text_hash, p.sketch, f.full_hash, f.modified_ns / 1000000
         FROM document_prints p JOIN files f ON f.id = p.file_id
         WHERE p.words >= ?1 AND f.missing_ns IS NULL ORDER BY f.modified_ns, f.id",
    )?;
    let mut rows = select.query([MIN_WORDS])?;
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    while let Some(row) = rows.next()? {
        let whole: Option<Vec<u8>> = row.get(4)?;
        if whole.is_some_and(|hash| !seen.insert(hash)) {
            continue;
        }
        let (sketch, _) = row.get_ref(3)?.as_blob().unwrap_or_default().as_chunks();
        all.push(Known {
            file: row.get(0)?,
            name: row.get(1)?,
            modified_ms: row.get(5)?,
            text_hash: row.get(2)?,
            sketch: sketch
                .iter()
                .map(|hash| u64::from_le_bytes(*hash))
                .collect(),
        });
    }
    Ok(all)
}

/// How much of the wording two documents have in common, in hundredths of the wording of both.
fn in_common(one: &[u64], other: &[u64]) -> usize {
    let (mut a, mut b) = (0, 0);
    let (mut both, mut seen) = (0, 0);
    // The smallest hashes of the two together are a fair sample of all their wording.
    while seen < KEEP && (a < one.len() || b < other.len()) {
        seen += 1;
        match (one.get(a), other.get(b)) {
            (Some(x), Some(y)) if x == y => {
                both += 1;
                a += 1;
                b += 1;
            }
            (Some(x), Some(y)) if x < y => a += 1,
            (Some(_), None) => a += 1,
            _ => b += 1,
        }
    }
    if seen == 0 {
        0
    } else {
        // Counted twice, because it is in both.
        200 * both / (seen + both)
    }
}

impl Known {
    pub fn file(&self) -> nearfold_versions::File<'_> {
        nearfold_versions::File {
            id: self.file,
            name: &self.name,
            modified_ms: self.modified_ms,
        }
    }
}

/// Every two documents with enough in common, of those that share one of their smallest hashes.
pub fn pairs(all: &[Known]) -> Vec<nearfold_versions::Pair> {
    let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut pairs = Vec::new();
    for (at, document) in all.iter().enumerate() {
        let smallest = &document.sketch[..document.sketch.len().min(LOOK_UP)];
        let near: BTreeSet<usize> = smallest
            .iter()
            .filter_map(|hash| by_hash.get(hash))
            .flatten()
            .copied()
            .collect();
        for other in near {
            let share = in_common(&all[other].sketch, &document.sketch);
            if share >= LIKELY {
                pairs.push(nearfold_versions::Pair {
                    one: all[other].file,
                    other: document.file,
                    percent: ((share + 2) / 5 * 5).min(95) as u8,
                    same_text: all[other].text_hash == document.text_hash,
                });
            }
        }
        for hash in smallest {
            let known = by_hash.entry(*hash).or_default();
            if known.len() < CROWD {
                known.push(at);
            }
        }
    }
    pairs
}

pub struct Group {
    first: i64,
    others: Vec<Member>,
}

struct Member {
    file: i64,
    /// Wording in common with the first, in hundredths.
    share: usize,
    same_text: bool,
    same_name: bool,
}

/// Puts each document with the older one it has most in common with, if that is enough.
pub fn group(all: &[Known]) -> Vec<Group> {
    let mut groups: Vec<(usize, Vec<Member>)> = Vec::new();
    let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
    for (at, document) in all.iter().enumerate() {
        let near: BTreeSet<usize> = document.sketch[..document.sketch.len().min(LOOK_UP)]
            .iter()
            .filter_map(|hash| by_hash.get(hash))
            .flatten()
            .copied()
            .collect();
        let best = near
            .into_iter()
            .map(|group| {
                (
                    in_common(&all[groups[group].0].sketch, &document.sketch),
                    group,
                )
            })
            .max_by_key(|&(share, group)| (share, std::cmp::Reverse(group)))
            .filter(|(share, _)| *share >= LIKELY);
        if let Some((share, group)) = best {
            let first = &all[groups[group].0];
            groups[group].1.push(Member {
                file: document.file,
                share,
                same_text: first.text_hash == document.text_hash,
                same_name: same_title(&first.name, &document.name),
            });
            continue;
        }
        for hash in document.sketch.iter().take(LOOK_UP) {
            let leaders = by_hash.entry(*hash).or_default();
            if leaders.len() < CROWD {
                leaders.push(groups.len());
            }
        }
        groups.push((at, Vec::new()));
    }
    let mut groups: Vec<Group> = groups
        .into_iter()
        .filter(|(_, others)| !others.is_empty())
        .map(|(first, others)| Group {
            first: all[first].file,
            others,
        })
        .collect();
    groups.sort_by_key(|group| (std::cmp::Reverse(group.others.len()), group.first));
    groups
}

/// Whether two names differ only in numbers, spaces and words such as "final".
fn same_title(one: &str, other: &str) -> bool {
    let title = |name: &str| -> Vec<String> {
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        stem.to_lowercase()
            .split(|letter: char| !letter.is_alphabetic())
            .filter(|word| {
                !matches!(
                    *word,
                    "" | "v"
                        | "ver"
                        | "version"
                        | "rev"
                        | "copy"
                        | "of"
                        | "final"
                        | "draft"
                        | "new"
                        | "old"
                )
            })
            .map(str::to_owned)
            .collect()
    };
    let one = title(one);
    !one.is_empty() && one == title(other)
}

pub fn page(
    connection: &Connection,
    groups: Vec<Group>,
    cursor: Option<&str>,
) -> Result<Page<SimilarGroup>> {
    let start: usize = cursor
        .map_or(Ok(0), str::parse)
        .map_err(|_| Error::invalid("The next page could not be found."))?;
    let total = groups.len();
    let mut select = connection.prepare_cached(search::ONE_FILE)?;
    let mut items = Vec::new();
    for group in groups.into_iter().skip(start).take(PAGE) {
        let mut row = |file: i64| select.query_row([file], search::read_row);
        // A file can leave the index while the list is made.
        let Ok(file) = row(group.first) else { continue };
        let more = group.others.len().saturating_sub(MEMBERS) as i64;
        let others = group
            .others
            .into_iter()
            .take(MEMBERS)
            .filter_map(|member| {
                Some(SimilarFile {
                    file: row(member.file).ok()?,
                    // No more exact than an estimate is, and all of it only when that is certain.
                    percent: if member.same_text {
                        100
                    } else {
                        ((member.share as i64 + 2) / 5 * 5).min(95)
                    },
                    same_text: member.same_text,
                    same_name: member.same_name,
                })
            })
            .collect();
        items.push(SimilarGroup { file, others, more });
    }
    Ok(Page {
        items,
        next_cursor: (total > start + PAGE).then(|| (start + PAGE).to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sketch(text: &str) -> Vec<u64> {
        print([text].into_iter())
            .sketch
            .as_chunks()
            .0
            .iter()
            .map(|hash| u64::from_le_bytes(*hash))
            .collect()
    }

    fn words(range: std::ops::Range<usize>) -> String {
        range.map(|number| format!("word{number} ")).collect()
    }

    #[test]
    fn the_estimate_is_close_to_what_is_really_in_common() {
        for (shared, own) in [(3000, 0), (2700, 300), (2100, 900), (1500, 1500), (0, 3000)] {
            let one = words(0..shared + own);
            let other = words(0..shared) + &words(90_000..90_000 + own);
            let real = 100 * shared / (shared + own);
            let guess = in_common(&sketch(&one), &sketch(&other));
            assert!(guess.abs_diff(real) <= 8, "{real} was estimated as {guess}");
        }
    }

    #[test]
    fn case_spaces_and_punctuation_do_not_matter_but_order_does() {
        let one = print(["The rent, is \"due\"", "in  March."].into_iter());
        assert_eq!(one.words, 6);
        assert_eq!(
            one.text_hash,
            print(["the RENT is due\nin March"].into_iter()).text_hash
        );
        assert_ne!(
            one.text_hash,
            print(["the rent is march in due"].into_iter()).text_hash
        );
        assert_eq!(print(["दो शब्द 東京都"].into_iter()).words, 5);
        assert_eq!(print([" - ", ""].into_iter()).words, 0);
    }

    #[test]
    fn titles_are_compared_without_versions() {
        assert!(same_title(
            "project-proposal-v1.docx",
            "Project Proposal (3) final.pdf"
        ));
        assert!(!same_title("project-proposal.docx", "project-plan.docx"));
        assert!(!same_title("2024.pdf", "2025.pdf"));
    }

    /// Prints how long a large library takes: `cargo test --release -- --ignored large_library`.
    #[test]
    #[ignore = "a measurement"]
    fn large_library() {
        let all: Vec<Known> = (0..50_000)
            .map(|at: usize| Known {
                file: at as i64,
                name: String::new(),
                modified_ms: None,
                text_hash: at.to_le_bytes().to_vec(),
                sketch: sketch(&(words(0..20) + &words(at / 2 * 1000..at / 2 * 1000 + 300))),
            })
            .collect();
        let started = std::time::Instant::now();
        let groups = group(&all).len();
        println!("{groups} groups in {:?}", started.elapsed());
        assert_eq!(groups, 25_000);
    }
}
