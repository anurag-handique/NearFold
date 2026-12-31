//! Tries the store by hand. The store's folder is made if it is missing.
//!
//! `manage <store folder> show <file>`, `import <file> [SHA-256]`, `list`, `verify <ID>` or `remove <ID>`

use nearfold_model_store::{Checksum, Error, Phase, Store};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let Some((store, command)) = arguments.split_first() else {
        eprintln!("The first argument is the store's folder. See the top of this example.");
        return ExitCode::FAILURE;
    };
    match run(Path::new(store), command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Not done: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(store: &Path, command: &[std::ffi::OsString]) -> Result<(), Error> {
    let store = Store::open(&std::path::absolute(store).map_err(|_| Error::StoreFailed)?)?;
    let word = |index: usize| command.get(index).and_then(|word| word.to_str());
    let id = || word(1).unwrap_or_default().parse::<Checksum>();
    let mut shown = None;
    let mut progress = |step: nearfold_model_store::Progress| {
        let percent = step.done * 100 / step.total.max(1);
        if percent.is_multiple_of(10)
            && shown.replace((step.phase, percent)) != Some((step.phase, percent))
        {
            let phase = match step.phase {
                Phase::Copying => "Copying",
                Phase::Checking => "Checking",
            };
            println!("{phase}: {percent}%");
        }
    };
    match (word(0), command.get(1)) {
        (Some(action @ ("show" | "import")), Some(file)) => {
            let preview = store.examine(Path::new(file))?;
            println!("File: {}", preview.file_name);
            println!("Name: {}", preview.title.as_deref().unwrap_or("unknown"));
            println!("Size: {} bytes", preview.size);
            println!("Licence, as stated by the file: {}", preview.licence);
            println!("Destination: {}", preview.destination.display());
            match preview.space.free {
                Some(free) => println!("Free disk space: {free} bytes"),
                None => println!("Free disk space: unknown"),
            }
            if action == "import" {
                let expected = word(2).map(str::parse).transpose()?;
                let result = store.import(&preview, expected, &|| false, &mut progress)?;
                println!("ID and SHA-256: {}", result.model.id);
                println!("Expected checksum: {}", result.model.expected_checksum);
                println!("Already there: {}", result.already_there);
            }
        }
        (Some("list"), _) => {
            let listing = store.list()?;
            for model in listing.models {
                println!("{} {} ({} bytes)", model.id, model.file_name, model.size);
            }
            for broken in listing.broken {
                println!("{} broken: {:?}", broken.id, broken.problem);
            }
        }
        (Some("verify"), _) => {
            let intact = store.verify(id()?, &|| false, &mut progress)?;
            println!("Intact: {intact}");
        }
        (Some("remove"), _) => {
            store.remove(id()?)?;
            println!("Removed.");
        }
        _ => println!("See the top of this example."),
    }
    Ok(())
}
