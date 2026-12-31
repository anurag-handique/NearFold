//! Shows the projects, configuration files and definitions of a folder: `map <folder> [definitions|everything]`
//!
//! `everything` also reads installed packages and build results.
//!
//! Reads files only. Links are not followed.

use nearfold_code_map::{Limits, Role, group, outline};
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let Some(top) = arguments.next().map(PathBuf::from) else {
        eprintln!("The first argument is the folder.");
        return;
    };
    let more = arguments.next();
    let all = more.is_some();
    let everything = more.is_some_and(|word| word == "everything");
    let mut files = Vec::new();
    list(&top, &top, &mut files);
    let groups = group(&files);
    let count =
        |wanted: &dyn Fn(usize) -> bool| (0..files.len()).filter(|&file| wanted(file)).count();
    for (number, project) in groups.projects.iter().enumerate() {
        let files = count(&|file| groups.files[file].project == Some(number));
        let folder = if project.folder.is_empty() {
            "."
        } else {
            &project.folder
        };
        println!("Project {folder} {:?}: {files} files", project.ecosystems);
    }
    for (name, info) in files.iter().zip(&groups.files) {
        if let Role::Config(kind) = info.role {
            println!("Configuration {name}: {kind:?}");
        }
        let Some(language) = info
            .language
            .filter(|_| everything || info.role != Role::Generated)
        else {
            continue;
        };
        let Ok(text) =
            fs::read(top.join(name)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        else {
            continue;
        };
        match outline(&text, language, &Limits::default(), &|| false) {
            Err(reason) => println!("Not read {name}: {reason}"),
            Ok(found) if all => {
                for item in found.definitions {
                    let inside = item.inside.unwrap_or_default();
                    println!(
                        "D\t{name}\t{}\t{:?}\t{}\t{inside}",
                        item.line, item.kind, item.name
                    );
                }
                for item in found.comments {
                    let first = item.text.lines().next().unwrap_or_default();
                    println!(
                        "C\t{name}\t{}\t{}\t{}\t{first}",
                        item.first_line, item.last_line, item.documentation
                    );
                }
                if found.unfinished {
                    println!("U\t{name}");
                }
            }
            Ok(found) => println!(
                "{name}: {} definitions, {} comments",
                found.definitions.len(),
                found.comments.len()
            ),
        }
    }
}

fn list(top: &Path, folder: &Path, files: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && entry.file_name() != ".git" => list(top, &path, files),
            Ok(kind) if kind.is_file() => {
                let name = path.strip_prefix(top).unwrap_or(&path);
                files.push(name.to_string_lossy().replace('\\', "/"));
            }
            _ => {}
        }
    }
}
