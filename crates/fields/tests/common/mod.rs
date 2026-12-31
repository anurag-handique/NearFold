//! Shows results as text: `Debug` of the values leaves them out on purpose.
#![allow(dead_code)]

use nearfold_fields::{Basis, Currency, Fields, Limits, Value, find};
use std::fmt::Display;

pub fn read(text: &str) -> Fields {
    find(text, &Limits::default(), &|| false).expect("the text is read")
}

fn show<T: Display>(value: &Value<T>) -> String {
    match value {
        Value::Clear(value) => value.to_string(),
        Value::Unclear(readings) => {
            let mut list: Vec<String> = readings.iter().map(ToString::to_string).collect();
            list.sort();
            format!("? {}", list.join(" | "))
        }
    }
}

/// "written = meaning" for each date. Unclear ones start with "?".
pub fn dates(text: &str) -> Vec<String> {
    read(text)
        .dates
        .iter()
        .map(|date| format!("{} = {}", &text[date.span.range()], show(&date.value)))
        .collect()
}

pub fn amounts(text: &str) -> Vec<String> {
    read(text)
        .amounts
        .iter()
        .map(|amount| {
            let currency = match amount.currency {
                Some(Currency::Rupee) => "Rs",
                Some(Currency::Dollar) => "$",
                Some(Currency::Euro) => "EUR",
                Some(Currency::Pound) => "GBP",
                None => "none",
            };
            let written = &text[amount.span.range()];
            format!("{written} = {currency} {}", show(&amount.value))
        })
        .collect()
}

/// The name, with "legal", "kind", "firm" or "label", and "?" if it is unsure.
pub fn names(text: &str) -> Vec<String> {
    read(text)
        .organisations
        .iter()
        .map(|name| {
            let basis = match name.basis {
                Basis::LegalForm => "legal",
                Basis::KindWord => "kind",
                Basis::FirmMark => "firm",
                Basis::Label => "label",
            };
            let sure = if name.sure { "" } else { "?" };
            format!("{} = {basis}{sure}", &text[name.span.range()])
        })
        .collect()
}

/// Compares every line, and shows all that differ at once.
pub fn check(find: fn(&str) -> Vec<String>, cases: &[(&str, &[&str])]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, expected)| {
            let found = find(text);
            (found != *expected)
                .then(|| format!("{text:?}\n  found    {found:?}\n  expected {expected:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
