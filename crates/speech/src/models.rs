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
    /// Speaks English.
    Kokoro,
    /// Speaks many languages. Used for Hindi.
    Supertonic,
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

/// What can read aloud, kept apart from [`MODELS`], which listen. Tried with our speech models: see research/voice.
pub const VOICES: &[Model] = &[
    Model {
        id: "kokoro-en",
        name: "Kokoro",
        language: "en",
        maker: "hexgrad, packed by the sherpa-onnx project",
        licence: "Apache-2.0",
        kind: Kind::Kokoro,
        files: &[
            ModelFile {
                name: "model.onnx",
                size: 325_560_556,
                sha256: "b40f62b166ac8164b0627ef48a0b358eda0985e272fb03ef5252e7206305da11",
            },
            ModelFile {
                name: "voices.bin",
                size: 28_200_960,
                sha256: "1c5a5b983d3d50d8586d437a51f3faa2da7919ce76a013c081e65671a3447c29",
            },
            ModelFile {
                name: "words.txt",
                size: 5_956_885,
                sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14",
            },
            ModelFile {
                name: "tokens.txt",
                size: 687,
                sha256: "6ebb6bb288f20f3ae8d004d3c2ca27697da27c037d75e81a60e2a6a663f95425",
            },
        ],
    },
    Model {
        id: "supertonic-hi",
        name: "Supertonic 3",
        language: "hi",
        maker: "Supertone, packed by the sherpa-onnx project",
        licence: "OpenRAIL-M",
        kind: Kind::Supertonic,
        files: &[
            ModelFile {
                name: "duration.onnx",
                size: 3_700_147,
                sha256: "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db",
            },
            ModelFile {
                name: "text.onnx",
                size: 36_416_150,
                sha256: "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff",
            },
            ModelFile {
                name: "vector.onnx",
                size: 78_400_833,
                sha256: "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd",
            },
            ModelFile {
                name: "vocoder.onnx",
                size: 25_991_073,
                sha256: "e923d60f53f95eb1ce235f1dc33ec56d9c057823c96fa6f8acf98f32b0da6152",
            },
            ModelFile {
                name: "tts.json",
                size: 8_253,
                sha256: "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09",
            },
            ModelFile {
                name: "letters.bin",
                size: 262_144,
                sha256: "8402ca48e5189a8950138580b0fff64db6f072f24ac07cd54ba8b2fbb9883b30",
            },
            ModelFile {
                name: "voices.bin",
                size: 517_168,
                sha256: "67d5209b0ee8ce6c74105ffbe12fe6a7628aea3b4ba2fcb308a4a67938a93ce8",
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
    fn the_voices_are_well_formed() {
        for voice in VOICES {
            assert!(["en", "hi"].contains(&voice.language));
            // Two models never share a folder.
            assert!(MODELS.iter().all(|model| model.id != voice.id));
            for file in voice.files {
                assert_eq!(file.sha256.len(), 64);
            }
        }
    }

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
