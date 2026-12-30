use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Creates a repeatable test folder. It writes only to a new or empty folder and never deletes.

Usage: cargo run --release -p nearfold-corpus -- --files <number> --out <folder> [--seed <number>]

Usual sizes are 1000, 10000, 50000 and 100000. The seed is 1 unless you choose another.";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let Some((files, out, seed)) = parse(&arguments) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match nearfold_corpus::generate(&out, files, seed) {
        Ok(summary) => {
            println!(
                "{}: {} files, {} folders, {} bytes, {} link loop, seed {seed}",
                out.display(),
                summary.files,
                summary.folders,
                summary.bytes,
                summary.links,
            );
            for item in summary.skipped {
                println!("skipped {item}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse(arguments: &[std::ffi::OsString]) -> Option<(usize, PathBuf, u64)> {
    let (mut files, mut out, mut seed) = (None, None, 1);
    let (pairs, rest) = arguments.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    for [name, value] in pairs {
        match name.to_str()? {
            "--files" => files = Some(value.to_str()?.parse().ok()?),
            "--out" => out = Some(PathBuf::from(value)),
            "--seed" => seed = value.to_str()?.parse().ok()?,
            _ => return None,
        }
    }
    Some((files?, out?, seed))
}
