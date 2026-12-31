//! Shows what is found in a text file: `fields <file>`. Reads that one file only.

use nearfold_fields::{Limits, Value, find};
use std::fmt::Display;

fn main() {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("The first argument is a text file.");
        return;
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => return eprintln!("The file could not be read: {error}"),
    };
    let started = std::time::Instant::now();
    let fields = match find(&text, &Limits::default(), &|| false) {
        Ok(fields) => fields,
        Err(reason) => return eprintln!("Not read: {reason}"),
    };
    let took = started.elapsed();
    for date in &fields.dates {
        println!(
            "{:?}\t{:?}\t{}",
            date.span.range(),
            &text[date.span.range()],
            show(&date.value)
        );
    }
    for amount in &fields.amounts {
        println!(
            "{:?}\t{:?}\t{}\t{:?}",
            amount.span.range(),
            &text[amount.span.range()],
            show(&amount.value),
            amount.currency
        );
    }
    for name in &fields.organisations {
        let sure = if name.sure { "sure" } else { "unsure" };
        println!(
            "{:?}\t{:?}\t{:?}\t{sure}",
            name.span.range(),
            &text[name.span.range()],
            name.basis
        );
    }
    println!("{fields:?} in {took:?}");
}

fn show<T: Display>(value: &Value<T>) -> String {
    match value {
        Value::Clear(value) => value.to_string(),
        Value::Unclear(readings) => {
            let list: Vec<String> = readings.iter().map(ToString::to_string).collect();
            format!("unclear: {}", list.join(" or "))
        }
    }
}
