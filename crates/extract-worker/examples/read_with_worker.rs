//! Reads files one after the other with one worker and prints what became of each, by number, never their name
//! or text.
//! For checking by hand.
//!
//! `cargo build --release -p nearfold-extract-pdf -p nearfold-extract-worker --bins --examples`, then
//! `target/release/examples/read_with_worker <file> ...`

use nearfold_extract_worker::protocol::{Item, Limits};
use nearfold_extract_worker::{Extractor, kind_of};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use std::{env, io};

fn main() -> io::Result<()> {
    // Examples are built into a folder below the programs.
    let this = env::current_exe()?;
    let folder = this.ancestors().nth(2).unwrap_or(Path::new(""));
    let worker = format!("nearfold-extract-worker{}", env::consts::EXE_SUFFIX);
    let mut extractor = Extractor::new(folder.join(worker), Limits::default(), None);
    let never = AtomicBool::new(false);
    for (number, path) in (1..).zip(env::args_os().skip(1).map(PathBuf::from)) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(kind) = kind_of(&name) else {
            println!("{number}: no reader");
            continue;
        };
        let started = Instant::now();
        let mut bytes = 0;
        let result = extractor.extract(&File::open(&path)?, kind, &never, |item| {
            if let Item::Text(part) = item {
                bytes += part.text.len();
            }
        });
        let time = started.elapsed();
        match result {
            Ok(summary) => println!("{number}: {bytes} bytes of text in {time:?}, {summary:?}"),
            Err(failure) => println!("{number}: {failure} after {time:?}"),
        }
    }
    Ok(())
}
