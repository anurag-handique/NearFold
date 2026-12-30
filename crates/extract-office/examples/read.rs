//! Reads files with the default limits and prints what happened, without printing any content unless
//! `--text` is given: `cargo run --release -p nearfold-extract-office --example read -- [--text] <file>...`

use nearfold_extract_office::{Kind, Limits, extract, list_zip};
use std::fs::File;
use std::path::Path;
use std::time::Instant;

fn main() {
    let mut show_text = false;
    for argument in std::env::args().skip(1) {
        if argument == "--text" {
            show_text = true;
            continue;
        }
        let name = Path::new(&argument)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let file = match File::open(&argument) {
            Ok(file) => file,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        let started = Instant::now();
        let limits = Limits::default();
        let result = if name.to_lowercase().ends_with(".zip") {
            list_zip(file, &limits, &|| false).map(|listing| {
                if show_text {
                    for entry in &listing.entries {
                        println!("  {entry:?}");
                    }
                }
                format!("{} items", listing.entries.len())
            })
        } else if let Some(kind) = Kind::from_name(&name) {
            let mut bytes = 0;
            extract(file, kind, &limits, &|| false, &mut |part| {
                bytes += part.text.len();
                if show_text {
                    println!("  [{}] {}", part.place, part.text);
                }
            })
            .map(|summary| format!("{bytes} bytes of text, {summary:?}"))
        } else {
            println!("{name}: not a type this crate reads");
            continue;
        };
        let time = started.elapsed();
        match result {
            Ok(done) => println!("{name}: {done}, {time:.1?}"),
            Err(reason) => println!("{name}: refused, {reason}, {time:.1?}"),
        }
    }
}
