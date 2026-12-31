//! The models that may be used, and the check of their files.

use nearfold_model_runner::{Failure, platform};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// How a model is built, and so how it is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Whisper,
    Conformer,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// Also the name of its folder.
    pub id: &'static str,
    pub name: &'static str,
    /// "en" or "hi".
    pub language: &'static str,
    pub maker: &'static str,
    pub licence: &'static str,
    pub kind: Kind,
    /// In the order that the host expects.
    pub files: &'static [ModelFile],
}

#[derive(Debug, PartialEq, Eq)]
pub struct ModelFile {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

impl Model {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

/// Measured with 30 English and 40 Hindi recordings of FLEURS on 2026-12-31: see research/voice.
pub const MODELS: &[Model] = &[
    Model {
        id: "whisper-base-en",
        name: "Whisper base",
        language: "en",
        maker: "OpenAI, packed by the sherpa-onnx project",
        licence: "MIT",
        kind: Kind::Whisper,
        files: &[
            ModelFile {
                name: "encoder.onnx",
                size: 29_120_534,
                sha256: "ef6b936f4c9b1d90a3b68634b60c4ed8576b26172b33c2535ec0e933c9edb823",
            },
            ModelFile {
                name: "decoder.onnx",
                size: 130_669_978,
                sha256: "f7162ad6db2dbef16cfaeaa7f945b9d7dd9c1b8d472f6aca82f2273d185e4d41",
            },
            ModelFile {
                name: "tokens.txt",
                size: 835_554,
                sha256: "306cd27f03c1a714eca7108e03d66b7dc042abe8c258b44c199a7ed9838dd930",
            },
        ],
    },
    Model {
        id: "indicconformer-hi",
        name: "IndicConformer Hindi",
        language: "hi",
        maker: "AI4Bharat, packed by Niranjan Yadav",
        licence: "MIT",
        kind: Kind::Conformer,
        files: &[
            ModelFile {
                name: "model.onnx",
                size: 197_595_593,
                sha256: "915c71e04dd7e5378a4057fdebb252b3a587188e4e99db6d7ce0909ad5ad05fa",
            },
            ModelFile {
                name: "tokens.txt",
                size: 67_605,
                sha256: "ee60967630213f31951817ac8b402b92ec18cce80718a24a49b388e56672dfb2",
            },
        ],
    },
];

/// Reads a whole file and compares it with the list. The file stays open, so that Windows keeps others from
/// changing it. It is never followed through a link, and never fetched from a cloud.
pub fn checked(path: &Path, known: &ModelFile, cancel: &AtomicBool) -> Result<File, Failure> {
    let unreadable = |_| Failure::ModelUnreadable;
    let metadata = fs::symlink_metadata(path).map_err(unreadable)?;
    if !metadata.is_file() || platform::is_cloud_only(&metadata) {
        return Err(Failure::ModelUnreadable);
    }
    let mut file = platform::open_model(path).map_err(unreadable)?;
    if metadata.len() != known.size {
        return Err(Failure::NotTrusted);
    }
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        match file.read(&mut buffer).map_err(unreadable)? {
            0 => break,
            count => hash.update(&buffer[..count]),
        }
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest == known.sha256 {
        Ok(file)
    } else {
        Err(Failure::NotTrusted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: ModelFile = ModelFile {
        name: "abc",
        size: 3,
        // The example from the SHA-256 standard.
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn the_shipped_list_is_well_formed() {
        for model in MODELS {
            assert!(["en", "hi"].contains(&model.language));
            assert_eq!(model.files.last().unwrap().name, "tokens.txt");
            assert_eq!(
                model.files.len(),
                if model.kind == Kind::Whisper { 3 } else { 2 }
            );
            for file in model.files {
                assert_eq!(file.sha256.len(), 64);
                assert!(
                    file.sha256
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                );
            }
        }
    }

    #[test]
    fn only_the_very_file_is_accepted() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("abc");
        let open = |cancel| checked(&path, &ABC, &AtomicBool::new(cancel)).map(drop);
        assert_eq!(open(false), Err(Failure::ModelUnreadable));
        fs::write(&path, "abd").unwrap();
        assert_eq!(open(false), Err(Failure::NotTrusted));
        fs::write(&path, "abcd").unwrap();
        assert_eq!(open(false), Err(Failure::NotTrusted));
        fs::write(&path, "abc").unwrap();
        assert_eq!(open(false), Ok(()));
        assert_eq!(open(true), Err(Failure::Cancelled));
    }
}
