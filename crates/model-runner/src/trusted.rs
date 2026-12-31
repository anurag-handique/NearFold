//! The model files that may be opened, and the check that a file is one of them.

use crate::message::{Failure, Purpose, Stamp};
use crate::platform;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustedModel {
    pub name: &'static str,
    pub purpose: Purpose,
    pub size: u64,
    /// 64 lower-case hexadecimal digits.
    pub sha256: &'static str,
}

/// llama.cpp has had holes in how it opens model files, so any other file is refused.
///
/// The two answer models of D-08 are exactly the files that were tested (`research/local-ai`). So is the
/// 16-bit file of the search model, from Docker Hub's "ai" catalogue. The 8-bit one is the file of its
/// maker on Hugging Face. It was not tried here: the 8-bit file that was tested was made from the 16-bit
/// one, with the same size but another description inside.
pub const TRUSTED: &[TrustedModel] = &[
    TrustedModel {
        name: "Gemma 4 E2B",
        purpose: Purpose::Answers,
        size: 2_620_370_976,
        sha256: "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889",
    },
    TrustedModel {
        name: "Qwen3.5 4B",
        purpose: Purpose::Answers,
        size: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
    TrustedModel {
        name: "nomic-embed-text-v2-moe",
        purpose: Purpose::Search,
        size: 512_225_120,
        sha256: "06e7a7e594a26985523c18383aba4aad39fe6e14f08ffc6ab5b554e1ccdc3cff",
    },
    TrustedModel {
        name: "nomic-embed-text-v2-moe (16-bit)",
        purpose: Purpose::Search,
        size: 957_680_480,
        sha256: "a5db3381f2e514d3490a3a31fe70eb1a65e95016c85c6c2c23223b810806594f",
    },
];

/// A model file that passed the check. It stays open: on Windows nobody can change, move or delete it
/// meanwhile, and on Linux a change shows in the stamp.
pub struct Checked {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub purpose: Purpose,
    file: File,
}

impl Checked {
    /// Reads the whole file, which takes seconds for a large one.
    pub fn open(
        path: &Path,
        trusted: &[TrustedModel],
        cancel: &AtomicBool,
    ) -> Result<Self, Failure> {
        let unreadable = |_| Failure::ModelUnreadable;
        // Looked at before opening, because opening a cloud-only file could download it.
        let metadata = fs::symlink_metadata(path).map_err(unreadable)?;
        if !path.is_absolute() || !metadata.is_file() || platform::is_cloud_only(&metadata) {
            return Err(Failure::ModelUnreadable);
        }
        let mut file = platform::open_model(path).map_err(unreadable)?;
        let stamp = platform::stamp(&file).map_err(unreadable)?;
        let mut candidates = trusted
            .iter()
            .filter(|model| model.size == stamp.size)
            .peekable();
        if candidates.peek().is_none() {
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
        let known = candidates.find(|model| model.sha256 == digest);
        let purpose = known.ok_or(Failure::NotTrusted)?.purpose;
        let checked = Self {
            path: path.to_owned(),
            stamp,
            purpose,
            file,
        };
        if checked.is_unchanged() {
            Ok(checked)
        } else {
            Err(Failure::ModelChanged)
        }
    }

    pub fn is_unchanged(&self) -> bool {
        platform::stamp(&self.file).is_ok_and(|stamp| stamp == self.stamp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_list_is_well_formed() {
        for model in TRUSTED {
            assert_eq!(model.sha256.len(), 64);
            assert!(
                model
                    .sha256
                    .bytes()
                    .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
            );
        }
    }

    #[test]
    fn only_a_listed_file_is_opened() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("model");
        let go = AtomicBool::new(false);
        let stop = AtomicBool::new(true);
        // The example from the SHA-256 standard.
        let abc = [TrustedModel {
            name: "abc",
            purpose: Purpose::Answers,
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        }];
        let open = |path: &Path, cancel| Checked::open(path, &abc, cancel).map(|_| ()).err();
        assert_eq!(open(&path, &go), Some(Failure::ModelUnreadable));
        assert_eq!(open(folder.path(), &go), Some(Failure::ModelUnreadable));
        assert_eq!(
            open(Path::new("model"), &go),
            Some(Failure::ModelUnreadable)
        );
        fs::write(&path, "abd").unwrap();
        assert_eq!(open(&path, &go), Some(Failure::NotTrusted));
        fs::write(&path, "abcd").unwrap();
        assert_eq!(open(&path, &go), Some(Failure::NotTrusted));
        fs::write(&path, "abc").unwrap();
        assert_eq!(open(&path, &go), None);
        assert_eq!(open(&path, &stop), Some(Failure::Cancelled));
        #[cfg(unix)]
        {
            let link = folder.path().join("link");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert_eq!(open(&link, &go), Some(Failure::ModelUnreadable));
        }
    }

    #[test]
    fn a_checked_file_cannot_change_unnoticed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("model");
        fs::write(&path, "abc").unwrap();
        let abc = [TrustedModel {
            name: "abc",
            purpose: Purpose::Answers,
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        }];
        let checked = Checked::open(&path, &abc, &AtomicBool::new(false)).unwrap();
        assert!(checked.is_unchanged());
        // The clock behind the times of a file moves in steps of a few milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let written = fs::write(&path, "abd");
        if cfg!(windows) {
            assert!(written.is_err());
            assert!(fs::rename(&path, folder.path().join("other")).is_err());
        } else {
            written.unwrap();
            assert!(!checked.is_unchanged());
        }
    }
}
