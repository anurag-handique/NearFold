use nearfold_corpus::{MAX_FILES, MIN_FILES, generate};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

type Found = BTreeMap<PathBuf, (Vec<u8>, SystemTime)>;

/// Reads every file below `folder` without following links. Returns the files and the link count.
fn read_all(folder: &Path) -> (Found, usize) {
    let (mut files, mut links, mut waiting) = (Found::new(), 0, vec![folder.to_path_buf()]);
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            let info = fs::symlink_metadata(&path).unwrap();
            if info.is_symlink() {
                links += 1;
            } else if info.is_dir() {
                waiting.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_path_buf();
                files.insert(name, (fs::read(&path).unwrap(), info.modified().unwrap()));
            }
        }
    }
    (files, links)
}

#[test]
fn makes_exactly_the_number_asked_for() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("corpus");
    let summary = generate(&target, 1000, 1).unwrap();
    let (files, links) = read_all(&target);

    assert_eq!(files.len(), 1000);
    assert_eq!(summary.files, 1000);
    assert_eq!(links, summary.links);
    assert_eq!(summary.links, 1, "skipped: {:?}", summary.skipped);
    let bytes: usize = files.values().map(|(content, _)| content.len()).sum();
    assert_eq!(bytes as u64, summary.bytes);
}

#[test]
fn includes_the_awkward_files() {
    let temp = tempfile::tempdir().unwrap();
    generate(temp.path(), MIN_FILES, 1).unwrap();
    let (files, _) = read_all(temp.path());
    let names: Vec<&str> = files
        .keys()
        .map(|path| path.file_name().unwrap().to_str().unwrap())
        .collect();

    assert!(names.iter().any(|name| name.len() == 255));
    assert!(names.contains(&"caf\u{e9}.txt") && names.contains(&"cafe\u{301}.txt"));
    assert!(files.keys().any(|path| path.as_os_str().len() > 300));
    assert!(files.values().any(|(content, _)| content.is_empty()));
}

#[test]
fn the_seed_decides_the_result() {
    let temp = tempfile::tempdir().unwrap();
    let make = |name: &str, seed| {
        let target = temp.path().join(name);
        generate(&target, 300, seed).unwrap();
        read_all(&target).0
    };
    let first = make("first", 7);
    assert!(first == make("same seed", 7));
    assert!(first != make("other seed", 8));
}

#[test]
fn refuses_a_folder_with_anything_in_it_and_leaves_it_alone() {
    let temp = tempfile::tempdir().unwrap();
    let precious = temp.path().join("precious.txt");
    fs::write(&precious, "keep me").unwrap();

    assert!(generate(temp.path(), 1000, 1).is_err());
    assert!(generate(&precious, 1000, 1).is_err());

    assert_eq!(fs::read(&precious).unwrap(), b"keep me");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
fn refuses_a_link_even_to_an_empty_folder() {
    let temp = tempfile::tempdir().unwrap();
    generate(&temp.path().join("corpus"), MIN_FILES, 1).unwrap();
    // The generator's own link loop is the link to test with; it needs no administrator rights.
    let link = temp.path().join("corpus/awkward/links/loop");
    let error = generate(&link, 1000, 1).unwrap_err();
    assert!(error.to_string().contains("it is a link"), "{error}");
}

#[test]
fn refuses_silly_sizes_and_a_missing_parent_without_creating_anything() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("corpus");
    assert!(generate(&target, MIN_FILES - 1, 1).is_err());
    assert!(generate(&target, MAX_FILES + 1, 1).is_err());
    assert!(generate(&target.join("inside"), 1000, 1).is_err());
    assert!(!target.exists());
}
