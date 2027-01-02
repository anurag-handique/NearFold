//! Asks for each name in the ways people say or misspell it, and counts how often it is found.
//!
//! Names come in on standard input, one a line. Only counts are printed, never a name.

use neofile_name_match::{Wanted, file_words, typed};
use std::io::{Read, stdin};
use std::time::{Duration, Instant};

const ASKED: usize = 250;
const SHOWN: usize = 8;

/// Writes a name as somebody would say or type it.
type Way = fn(&str) -> Option<String>;

fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = ' ';
    for letter in name.chars() {
        let turns = before.is_ascii_digit() != letter.is_ascii_digit()
            || (before.is_lowercase() && letter.is_uppercase());
        if !letter.is_alphanumeric() || turns {
            words.push(String::new());
        }
        if letter.is_alphanumeric() {
            words.last_mut().unwrap().extend(letter.to_lowercase());
        }
        before = letter;
    }
    words.retain(|word| !word.is_empty());
    words
}

fn digits_said(words: &[String]) -> String {
    const ONES: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    let said = |word: &String| {
        if word.len() <= 2 && word.bytes().all(|byte| byte.is_ascii_digit()) {
            let each: Vec<&str> = word
                .bytes()
                .map(|byte| ONES[usize::from(byte - b'0')])
                .collect();
            each.join(" ")
        } else {
            word.clone()
        }
    };
    words.iter().map(said).collect::<Vec<_>>().join(" ")
}

/// Two letters in the middle of the longest word change places.
fn slip(words: &[String]) -> Option<String> {
    let at = (0..words.len()).max_by_key(|&at| words[at].chars().count())?;
    let mut letters: Vec<char> = words[at].chars().collect();
    let middle = letters.len() / 2;
    if letters.len() < 5
        || letters[middle] == letters[middle - 1]
        || letters[middle].is_ascii_digit()
    {
        return None;
    }
    letters.swap(middle, middle - 1);
    let mut words = words.to_vec();
    words[at] = letters.into_iter().collect();
    Some(words.join(" "))
}

fn main() {
    let mut text = String::new();
    stdin().read_to_string(&mut text).unwrap();
    let mut names: Vec<&str> = text.lines().filter(|name| !name.is_empty()).collect();
    names.sort_unstable();
    names.dedup();
    let step = (names.len() / ASKED).max(1);
    let same = |a: &str, b: &str| words(a).concat() == words(b).concat();
    let ways: [(&str, Way); 6] = [
        ("as written", |name| Some(name.to_owned())),
        ("spoken with dot", |name| {
            let (stem, end) = name.rsplit_once('.')?;
            Some(format!(
                "{} dot {}",
                words(stem).join(" "),
                words(end).join(" ")
            ))
        }),
        ("without the type", |name| {
            Some(words(name.rsplit_once('.')?.0).join(" "))
        }),
        ("digits as words", |name| Some(digits_said(&words(name)))),
        ("two letters swapped", |name| slip(&words(name))),
        ("words in reverse", |name| {
            let mut words = words(name.rsplit_once('.')?.0);
            words.reverse();
            (words.len() > 1).then(|| words.join(" "))
        }),
    ];
    println!("{} different names", names.len());
    for (what, way) in ways {
        let (mut asked, mut first, mut listed, mut slowest) = (0, 0, 0, Duration::ZERO);
        for name in names.iter().step_by(step) {
            let Some(said) = way(name) else { continue };
            let begun = Instant::now();
            let Some(wanted) = Wanted::new(&typed(&file_words(&said))) else {
                continue;
            };
            let mut found: Vec<(u32, &str)> = names
                .iter()
                .filter_map(|name| Some((wanted.score(name)?, *name)))
                .collect();
            found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            slowest = slowest.max(begun.elapsed());
            asked += 1;
            let best = found.first().map_or(0, |(score, _)| *score);
            let own = found
                .iter()
                .position(|(_, other)| other == name || same(other, name));
            first += usize::from(own.is_some_and(|own| found[own].0 == best));
            listed += usize::from(own.is_some_and(|own| own < SHOWN));
        }
        println!(
            "{what}: {asked} asked, {first} best, {listed} in the first {SHOWN}, slowest {slowest:.0?}"
        );
    }
}
