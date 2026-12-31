#![allow(dead_code)] // Each test program uses its own part of this.

use nearfold_extract_worker::Extractor;
use nearfold_extract_worker::protocol::{Failure, Item, Kind, Limits, Ocr, Place, Summary, Task};
use std::env::consts::EXE_SUFFIX;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::AtomicBool;

/// The worker, with the PDF reader next to it.
pub fn worker() -> PathBuf {
    static READER: Once = Once::new();
    let worker = PathBuf::from(env!("CARGO_BIN_EXE_nearfold-extract-worker"));
    // `cargo test --workspace` has just built the reader. Cargo does not build the programs of other
    // packages for the tests of one package, so this helps when only these tests are run. An existing
    // one is used as it is: after changing the PDF crate, build it first.
    READER.call_once(|| {
        let reader = worker.with_file_name(program("nearfold-extract-pdf"));
        if !reader.is_file() {
            let mut build = Command::new(env!("CARGO"));
            build.args(["build", "--quiet", "--locked", "--offline"]);
            build.args(["-p", "nearfold-extract-pdf", "--bins"]);
            if !cfg!(debug_assertions) {
                build.arg("--release");
            }
            assert!(build.status().unwrap().success());
        }
        assert!(reader.is_file());
    });
    worker
}

pub fn program(name: &str) -> String {
    format!("{name}{EXE_SUFFIX}")
}

/// A folder on the same disk as the programs, so that they can be linked instead of copied.
pub fn folder() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

/// Puts the worker and the PDF reader in `folder`, as if Nearfold were installed there.
pub fn install(folder: &Path) -> PathBuf {
    let worker = worker();
    for name in ["nearfold-extract-pdf", "nearfold-extract-worker"] {
        place(
            &worker.with_file_name(program(name)),
            &folder.join(program(name)),
        );
    }
    folder.join(worker.file_name().unwrap())
}

pub fn place(from: &Path, to: &Path) {
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to).unwrap();
    }
}

pub fn extractor(limits: Limits) -> Extractor {
    Extractor::new(worker(), limits, None)
}

pub fn ocr(program: PathBuf, folder: &Path) -> Ocr {
    Ocr {
        program,
        data: folder.to_owned(),
        temporary: folder.join("temporary"),
        languages: vec!["eng".into()],
    }
}

/// From the tests of the two reading crates: generated, see there.
pub fn fixture(name: &str) -> File {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let owner = if name.ends_with(".pdf") {
        "extract-pdf"
    } else {
        "extract-office"
    };
    File::open(crates.join(owner).join("tests/fixtures").join(name)).unwrap()
}

pub fn file(bytes: &[u8]) -> File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file
}

pub type Read = (Result<Summary, Failure>, Vec<Item>);

pub fn read(extractor: &mut Extractor, file: &File, kind: Kind) -> Read {
    run(extractor, file, &Task::Read(kind))
}

pub fn run(extractor: &mut Extractor, file: &File, task: &Task) -> Read {
    let mut items = Vec::new();
    let never = AtomicBool::new(false);
    let result = extractor.run(file, task, &never, |item| items.push(item));
    (result, items)
}

pub fn text(items: &[Item]) -> String {
    let texts: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::Text(part) => Some(part.text.as_str()),
            _ => None,
        })
        .collect();
    texts.join("\n")
}

pub fn text_bytes(items: &[Item]) -> usize {
    let bytes = |item: &Item| match item {
        Item::Text(part) => part.text.len(),
        _ => 0,
    };
    items.iter().map(bytes).sum()
}

pub fn place_of(item: &Item) -> &Place {
    match item {
        Item::Text(part) => &part.place,
        _ => panic!("not text"),
    }
}

/// Two pages: the first says `words`, the second unpacks to `bytes`.
pub fn bomb(words: &str, bytes: usize) -> Vec<u8> {
    let stream = |entries: &str, data: &[u8]| {
        let mut out = format!("<<{entries}/Length {}>>\nstream\n", data.len()).into_bytes();
        out.extend(data);
        out.extend(b"\nendstream");
        out
    };
    let page = |contents: u32| {
        format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents {contents} 0 R\
             /Resources<</Font<</F1 3 0 R>>>>>>"
        )
        .into_bytes()
    };
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[4 0 R 6 0 R]/Count 2>>".to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
        page(5),
        stream(
            "",
            format!("BT /F1 14 Tf 40 700 Td ({words}) Tj ET").as_bytes(),
        ),
        page(7),
        // Each pair of bytes stands for 128 spaces.
        stream("/Filter/RunLengthDecode", &[129, b' '].repeat(bytes / 128)),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = String::from("xref\n0 8\n0000000000 65535 f \n");
    for (index, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", index + 1).bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(table.bytes());
    out.extend(format!("trailer\n<</Size 8/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n").bytes());
    out
}

pub fn kill(process: u32) {
    let id = process.to_string();
    let status = if cfg!(windows) {
        Command::new("taskkill").args(["/F", "/PID", &id]).status()
    } else {
        Command::new("kill").args(["-9", &id]).status()
    };
    assert!(status.unwrap().success());
}
