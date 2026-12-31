//! Reads one PDF or picture and prints its pages, for checking by hand.
//!
//! `cargo build --release -p nearfold-extract-pdf --bins --example read`, then
//! `target/release/examples/read <file> [<tesseract program> <tessdata folder> eng hin ...]`
//!
//! Tesseract must be a copy inside `target/release`, because no other is accepted.

use nearfold_extract_pdf::{Ocr, Options, extract};
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use std::{env, fs::File};

fn main() {
    let mut arguments = env::args_os().skip(1);
    let Some(path) = arguments.next() else {
        eprintln!("Give the path of a PDF.");
        return;
    };
    let ocr = arguments.next().map(|program| Ocr {
        program: program.into(),
        data: arguments.next().unwrap_or_default().into(),
        temporary: env::temp_dir().join("nearfold-example"),
        languages: arguments
            .map(|code| code.to_string_lossy().into_owned())
            .collect(),
    });
    let picture = std::path::Path::new(&path)
        .extension()
        .is_some_and(|end| !end.eq_ignore_ascii_case("pdf"));
    let options = Options {
        ocr,
        picture,
        ..Options::default()
    };
    let program = env::current_exe().expect("own path");
    let worker = program
        .ancestors()
        .nth(2)
        .expect("target folder")
        .join(format!("nearfold-extract-pdf{}", env::consts::EXE_SUFFIX));
    let file = File::open(path).expect("open the file");
    let mut started = Instant::now();
    let result = extract(&worker, &file, &options, &AtomicBool::new(false), |page| {
        println!(
            "--- page {} {:?} {:?} {} ms\n{}",
            page.number,
            page.source,
            page.problem,
            started.elapsed().as_millis(),
            page.text
        );
        started = Instant::now();
    });
    println!("--- {result:?}");
}
