//! Small made-up model files. They have the right layout and hold no model.

// Each test program uses only a part of this.
#![allow(dead_code)]

use nearfold_model_store::{Checksum, Error, Imported, Preview, Store};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub struct Gguf {
    pub version: u32,
    pub entries: Vec<(String, Vec<u8>)>,
    /// The start of each tensor in the data.
    pub tensors: Vec<u64>,
    pub data: Vec<u8>,
}

pub fn text(value: &str) -> Vec<u8> {
    [&(value.len() as u64).to_le_bytes()[..], value.as_bytes()].concat()
}

impl Gguf {
    pub fn new() -> Self {
        Self {
            version: 3,
            entries: Vec::new(),
            tensors: vec![0, 64],
            data: (0..3_000_000_u32)
                .map(|number| ((number * 31) >> 3) as u8)
                .collect(),
        }
    }

    pub fn licensed() -> Self {
        Self::new()
            .with_text("general.name", "Made-up model")
            .with_text("general.license", "apache-2.0")
    }

    pub fn with(mut self, key: &str, kind: u32, value: &[u8]) -> Self {
        self.entries
            .push((key.to_owned(), [&kind.to_le_bytes()[..], value].concat()));
        self
    }

    pub fn with_text(self, key: &str, value: &str) -> Self {
        self.with(key, 8, &text(value))
    }

    /// Everything before the tensor data.
    pub fn header(&self) -> Vec<u8> {
        let mut out = b"GGUF".to_vec();
        out.extend(self.version.to_le_bytes());
        out.extend((self.tensors.len() as u64).to_le_bytes());
        out.extend((self.entries.len() as u64).to_le_bytes());
        for (key, value) in &self.entries {
            out.extend(text(key));
            out.extend(value);
        }
        for (number, start) in self.tensors.iter().enumerate() {
            out.extend(text(&format!("blk.{number}")));
            out.extend(1_u32.to_le_bytes());
            out.extend(16_u64.to_le_bytes());
            out.extend(0_u32.to_le_bytes());
            out.extend(start.to_le_bytes());
        }
        out.resize(out.len().next_multiple_of(32), 0);
        out
    }

    pub fn bytes(&self) -> Vec<u8> {
        [self.header(), self.data.clone()].concat()
    }
}

/// A temporary folder with the user's files in one place and the store in another.
pub struct Desk {
    pub folder: TempDir,
}

impl Desk {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("user")).unwrap();
        Self { folder }
    }

    pub fn store_path(&self) -> PathBuf {
        self.folder.path().join("app").join("store")
    }

    pub fn store(&self) -> Store {
        Store::open(&self.store_path()).unwrap()
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.path().join("user").join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Nothing half-finished is left, and nothing broken is listed.
    pub fn assert_tidy(&self, models: usize) {
        let listing = self.store().list().unwrap();
        assert_eq!(listing.models.len(), models);
        assert_eq!(listing.broken, []);
        assert_eq!(names(&self.store_path().join("incoming")).len(), 0);
        assert_eq!(names(&self.store_path().join("models")).len(), models);
    }
}

pub fn names(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

pub fn import(
    store: &Store,
    preview: &Preview,
    expected: Option<Checksum>,
) -> Result<Imported, Error> {
    store.import(preview, expected, &|| false, &mut |_| {})
}

pub fn verify(store: &Store, id: Checksum) -> Result<bool, Error> {
    store.verify(id, &|| false, &mut |_| {})
}
