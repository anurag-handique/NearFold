//! Makes small PDFs, and runs the real worker program on them.
#![allow(dead_code)] // Each test file uses a part of this.

use nearfold_extract_pdf::{Failure, Options, Page, extract};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub fn worker() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_nearfold-extract-pdf"))
}

/// Puts the worker in `folder`, as if Nearfold were installed there: Tesseract is only accepted from
/// the worker's own folder.
pub fn install(folder: &Path) -> PathBuf {
    let path = folder.join(worker().file_name().unwrap());
    #[cfg(unix)]
    std::os::unix::fs::symlink(worker(), &path).unwrap();
    #[cfg(windows)]
    std::fs::copy(worker(), &path).unwrap();
    path
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub fn read(file: &File, options: &Options) -> (Result<u32, Failure>, Vec<Page>) {
    read_with(worker(), file, options)
}

pub fn read_with(
    worker: &Path,
    file: &File,
    options: &Options,
) -> (Result<u32, Failure>, Vec<Page>) {
    let mut pages = Vec::new();
    let result = extract(worker, file, options, &AtomicBool::new(false), |page| {
        pages.push(page);
    });
    (result, pages)
}

pub fn read_bytes(bytes: &[u8], options: &Options) -> (Result<u32, Failure>, Vec<Page>) {
    read(&file(bytes), options)
}

pub fn file(bytes: &[u8]) -> File {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(bytes).unwrap();
    file
}

/// A PDF from numbered objects. Object 1 is the catalogue.
pub fn pdf(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n", index + 1).bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for place in places {
        out.extend(format!("{place:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    out
}

pub fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<<{entries}/Length {}>>\nstream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend(b"\nendstream");
    out
}

/// What one page holds: its resources besides the font, and its drawing commands.
pub struct Content {
    pub resources: String,
    pub commands: Vec<u8>,
}

pub fn text(words: &str) -> Content {
    Content {
        resources: String::new(),
        commands: format!("BT /F1 14 Tf 40 700 Td ({words}) Tj ET").into_bytes(),
    }
}

/// A document with these pages. `extra` objects are numbered from [`first_extra`].
pub fn document(pages: &[Content], extra: &[Vec<u8>]) -> Vec<u8> {
    pdf(&document_objects(pages, extra))
}

/// Pages and their contents alternate from object 4 on.
pub fn document_objects(pages: &[Content], extra: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let kids: String = (0..pages.len())
        .map(|index| format!("{} 0 R ", 4 + index * 2))
        .collect();
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[{kids}]/Count {}>>", pages.len()).into_bytes(),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
    ];
    for (index, page) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents {} 0 R\
                 /Resources<</Font<</F1 3 0 R>>{}>>>>",
                5 + index * 2,
                page.resources
            )
            .into_bytes(),
        );
        objects.push(stream("", &page.commands));
    }
    objects.extend_from_slice(extra);
    objects
}

/// The object number of the first extra object in a document with this many pages.
pub fn first_extra(pages: usize) -> usize {
    4 + pages * 2
}

/// A page that is one picture, held in the given object.
pub fn picture(object: usize) -> Content {
    Content {
        resources: format!("/XObject<</Im1 {object} 0 R>>"),
        commands: b"q 595 0 0 842 0 0 cm /Im1 Do Q".to_vec(),
    }
}

/// A grey picture with black bars, so that it is not blank.
pub fn bars(width: usize, height: usize) -> Vec<u8> {
    let data: Vec<u8> = (0..width * height)
        .map(|at| if at / width % 40 < 6 { 0 } else { 255 })
        .collect();
    stream(
        &format!(
            "/Type/XObject/Subtype/Image/Width {width}/Height {height}\
             /ColorSpace/DeviceGray/BitsPerComponent 8"
        ),
        &data,
    )
}
