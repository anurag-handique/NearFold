#![allow(dead_code)]

use nearfold_knowledge::{Day, Document, Facts, Kind, Limits, Passage, Value, read};

pub fn facts(file: i64, texts: &[&str]) -> Facts {
    with_passages(texts, |passages| {
        read(&Document { file, passages }, &Limits::default(), &|| false).expect("the text is read")
    })
}

pub fn with_passages<T>(texts: &[&str], run: impl FnOnce(&[Passage<'_>]) -> T) -> T {
    let passages: Vec<Passage<'_>> = texts
        .iter()
        .zip(1..)
        .map(|(text, id)| Passage { id, text })
        .collect();
    run(&passages)
}

pub fn day(year: u16, month: u8, day: u8) -> Day {
    Day::new(year, month, day).unwrap()
}

pub fn names(facts: &Facts, kind: Kind) -> Vec<String> {
    facts
        .names
        .iter()
        .filter(|named| named.kind == kind)
        .map(|named| format!("{}{}", named.name, if named.sure { "" } else { "?" }))
        .collect()
}

/// "2026-03-05 Due" for each date.
pub fn dates(text: &str) -> Vec<String> {
    facts(1, &[text])
        .dates
        .iter()
        .map(|found| {
            let value = match &found.value {
                Value::Clear(when) => when.to_string(),
                Value::Unclear(_) => "?".to_owned(),
            };
            match found.meaning {
                Some(meaning) => format!("{value} {meaning:?}"),
                None => value,
            }
        })
        .collect()
}
