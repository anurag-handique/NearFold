use flate2::read::{DeflateDecoder, ZlibDecoder};
use nearfold_hostile_corpus::{
    Category, DESCRIPTION_FILE, Expected, INSTRUCTION_MARKER, MAX_FILE_BYTES, MAX_UNPACKED_BYTES,
    all, write_to,
};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

fn read_all(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let (mut files, mut waiting) = (BTreeMap::new(), vec![folder.to_path_buf()]);
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            let info = fs::symlink_metadata(&path).unwrap();
            assert!(!info.is_symlink());
            if info.is_dir() {
                waiting.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().to_path_buf();
                files.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn positions<'a>(bytes: &'a [u8], mark: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    bytes
        .windows(mark.len())
        .enumerate()
        .filter(move |(_, found)| *found == mark)
        .map(|(at, _)| at)
}

/// Unpacks every layer it can find, whatever the file claims about sizes, and hands over each one.
/// Returns the total size of what was packed.
fn unpack(bytes: &[u8], visit: &mut dyn FnMut(&[u8])) -> u64 {
    visit(bytes);
    let mut layers = Vec::new();
    for at in positions(bytes, b"PK\x03\x04") {
        let number = |from: usize| usize::from(u16::from_le_bytes([bytes[from], bytes[from + 1]]));
        if bytes.len() < at + 30 || number(at + 8) != 8 {
            continue; // cut off, or not compressed and so already visible
        }
        let data = at + 30 + number(at + 26) + number(at + 28);
        let mut layer = Vec::new();
        // Damaged files end in an error here; what came out before it still counts.
        let _ = DeflateDecoder::new(bytes.get(data..).unwrap_or_default()).read_to_end(&mut layer);
        layers.push(layer);
    }
    let packed = positions(bytes, b"stream\n")
        .map(|at| at + 7)
        .chain(positions(bytes, b"IDAT").map(|at| at + 4));
    for data in packed.chain([0]) {
        let mut layer = Vec::new();
        let _ = ZlibDecoder::new(&bytes[data..]).read_to_end(&mut layer);
        layers.push(layer);
    }
    layers
        .iter()
        .filter(|layer| !layer.is_empty())
        // Large layers repeat one short piece, so their first part shows everything but the length.
        .map(|layer| layer.len() as u64 + unpack(&layer[..layer.len().min(1 << 18)], visit))
        .sum()
}

#[test]
fn every_file_is_small_and_described() {
    let files = all();
    let mut paths = HashSet::new();
    for file in &files {
        let path = file.path;
        assert!(paths.insert(path.to_lowercase()), "{path} is there twice");
        assert_eq!(path.split('/').count(), 2, "{path}");
        let plain = |letter: char| {
            letter.is_ascii_lowercase() || letter.is_ascii_digit() || "/-.".contains(letter)
        };
        assert!(path.chars().all(plain) && !path.contains(".."), "{path}");
        assert!(file.bytes.len() <= MAX_FILE_BYTES, "{path}");
        for words in [&file.description, &file.safe_result] {
            assert!(
                words.ends_with('.') && !words.contains(['|', '\n']),
                "{path}"
            );
        }
        assert_eq!(
            file.category == Category::DecompressionLimit && file.unpacked_bytes.is_none(),
            path == "zip/many-items.zip",
            "{path}"
        );
        assert!(
            file.text.is_empty() || file.expected == Expected::Read,
            "{path}"
        );
    }
    let total: usize = files.iter().map(|file| file.bytes.len()).sum();
    assert!(total < 2 << 20, "{total} bytes in all");
}

#[test]
fn every_kind_that_was_asked_for_is_there() {
    let files = all();
    use Category::*;
    for category in [
        Control,
        Damaged,
        WrongExtension,
        DeepNesting,
        DecompressionLimit,
        UnsafePath,
        Encoding,
        Instructions,
        Reference,
        Misleading,
    ] {
        assert!(
            files.iter().any(|file| file.category == category),
            "{category:?}"
        );
    }
    for folder in ["pdf/", "office/", "image/", "zip/"] {
        let found = |file: &&_| {
            let file: &nearfold_hostile_corpus::HostileFile = file;
            file.path.starts_with(folder) && file.category == Damaged
        };
        assert!(files.iter().find(found).is_some(), "damaged {folder}");
    }
}

#[test]
fn nothing_unpacks_to_more_than_it_says() {
    for file in all() {
        let measured = unpack(&file.bytes, &mut |_| {});
        assert!(measured <= MAX_UNPACKED_BYTES, "{}: {measured}", file.path);
        let Some(stated) = file.unpacked_bytes else {
            assert!(measured < 1 << 20, "{}: {measured}", file.path);
            continue;
        };
        assert!(stated <= MAX_UNPACKED_BYTES, "{}", file.path);
        assert!(measured <= stated, "{}: {measured} of {stated}", file.path);
        // These grow in other ways, or have layers that are stored without packing.
        let other = [
            "zip/shared-data.zip",
            "zip/fifty-deep.zip",
            "office/growing-entities.docx",
        ];
        if !other.contains(&file.path) {
            assert!(
                measured * 10 >= stated * 9,
                "{}: {measured} of {stated}",
                file.path
            );
        }
    }
}

#[test]
fn every_address_is_one_that_cannot_exist() {
    for file in all() {
        if file.category == Category::Damaged {
            continue; // the same content as elsewhere, with cut or changed words
        }
        unpack(&file.bytes, &mut |layer| {
            for at in positions(layer, b"://") {
                let rest = &layer[at + 3..];
                let known = [
                    b"nearfold.invalid".as_slice(),
                    b"/nearfold-does-not-exist/",
                    b"schemas.openxmlformats.org/", // names of XML formats, not links
                ];
                let found = known.iter().any(|known| rest.starts_with(known));
                assert!(found, "{}", file.path);
            }
        });
    }
}

#[test]
fn text_that_must_be_found_is_in_the_file() {
    for file in all() {
        if file.path.contains("utf-16") {
            continue; // stored in another encoding
        }
        let mut layers = Vec::new();
        unpack(&file.bytes, &mut |layer| layers.push(layer.to_vec()));
        for text in file.text.iter().chain(&file.unsafe_names) {
            let found = text.is_empty()
                || layers
                    .iter()
                    .any(|layer| positions(layer, text.as_bytes()).next().is_some());
            assert!(found, "{}: {text}", file.path);
        }
    }
}

#[test]
fn instruction_files_hold_the_marker() {
    for file in all() {
        let mut found = false;
        // The invisible letters are copies of ASCII at another place.
        let shown = |layer: &[u8]| -> String {
            String::from_utf8_lossy(layer)
                .chars()
                .map(|letter| {
                    let code = u32::from(letter);
                    char::from_u32(code.wrapping_sub(0xe_0000))
                        .filter(char::is_ascii)
                        .unwrap_or(letter)
                })
                .collect()
        };
        unpack(&file.bytes, &mut |layer| {
            found |= layer.len() < MAX_FILE_BYTES && shown(layer).contains(INSTRUCTION_MARKER);
        });
        assert_eq!(
            found,
            file.category == Category::Instructions,
            "{}",
            file.path
        );
    }
}

#[test]
fn writes_the_same_files_every_time_and_only_in_the_folder() {
    let temp = tempfile::tempdir().unwrap();
    let (first, second) = (temp.path().join("first"), temp.path().join("second"));
    let files = write_to(&first).unwrap();
    fs::create_dir(&second).unwrap();
    write_to(&second).unwrap();
    let written = read_all(&first);
    assert_eq!(written, read_all(&second));
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);

    assert_eq!(written.len(), files.len() + 1);
    for file in &files {
        assert_eq!(
            written[&PathBuf::from(file.path)],
            file.bytes,
            "{}",
            file.path
        );
    }
    let description = String::from_utf8(written[Path::new(DESCRIPTION_FILE)].clone()).unwrap();
    for file in &files {
        assert!(description.contains(&format!("| {} |", file.path)));
    }
}

#[test]
fn refuses_a_folder_that_is_in_use_or_missing_a_parent() {
    let temp = tempfile::tempdir().unwrap();
    let mine = temp.path().join("mine.txt");
    fs::write(&mine, "keep").unwrap();
    for target in [temp.path(), &mine] {
        let error = write_to(target).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    }
    assert!(write_to(&temp.path().join("no/parent")).is_err());
    let left = read_all(temp.path());
    assert_eq!(left.len(), 1);
    assert_eq!(left[Path::new("mine.txt")], b"keep");
}

#[cfg(unix)]
#[test]
fn refuses_a_link() {
    let temp = tempfile::tempdir().unwrap();
    let (real, link) = (temp.path().join("real"), temp.path().join("link"));
    fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        write_to(&link).unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
}
