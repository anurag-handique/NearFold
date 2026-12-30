use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
Creates small, harmless files that are hard to read safely, with a list of what they are.
It writes only to a new or empty folder and never deletes.

Usage: cargo run -p nearfold-hostile-corpus -- <folder>";

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(folder), None) = (arguments.next(), arguments.next()) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if folder.to_string_lossy().starts_with('-') {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let folder = Path::new(&folder);
    match nearfold_hostile_corpus::write_to(folder) {
        Ok(files) => {
            let bytes: usize = files.iter().map(|file| file.bytes.len()).sum();
            println!(
                "{}: {} files, {bytes} bytes. {} describes them.",
                folder.display(),
                files.len(),
                nearfold_hostile_corpus::DESCRIPTION_FILE
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
