use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// Why something was not done. Unless a variant says otherwise, the store is as it was before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Error {
    /// The chosen file is missing.
    NotFound,
    /// The chosen file is a link. Choose the file it points to.
    Link,
    /// The chosen file is only in the cloud. Reading it would download it.
    CloudOnly,
    /// The chosen item is a folder or a device.
    NotAFile,
    /// The system reported an error while reading the chosen file.
    Unreadable,
    /// Not a GGUF file.
    NotAModel,
    /// A GGUF file of a kind that is not supported: an old version, one part of several, or one
    /// without any model data.
    Unsupported,
    /// The model file is shorter than it says, as after a download that was cut off.
    Incomplete,
    /// The start of the model file makes no sense.
    Damaged,
    /// The chosen file is no longer the one that was examined.
    Changed,
    NotEnoughSpace,
    /// The text given as the expected checksum is not a SHA-256 checksum.
    InvalidChecksum,
    /// The file does not have the expected checksum.
    ChecksumMismatch,
    /// What was read back is not what was written. The disk may be failing.
    CopyDiffers,
    Cancelled,
    /// Another import or removal is running, perhaps in another window.
    Busy,
    NoSuchModel,
    /// The model could not be moved, probably because a program is using it.
    InUse,
    /// The model's folder holds files that the store did not put there. Nothing was removed.
    UnexpectedFiles,
    /// The store's folder cannot be used, or could not be read or written.
    StoreFailed,
}

impl Error {
    /// A fixed code for the log. Never holds a path, a name or file content.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Link => "link",
            Self::CloudOnly => "cloud_only",
            Self::NotAFile => "not_a_file",
            Self::Unreadable => "unreadable",
            Self::NotAModel => "not_a_model",
            Self::Unsupported => "unsupported",
            Self::Incomplete => "incomplete",
            Self::Damaged => "damaged",
            Self::Changed => "changed",
            Self::NotEnoughSpace => "not_enough_space",
            Self::InvalidChecksum => "invalid_checksum",
            Self::ChecksumMismatch => "checksum_mismatch",
            Self::CopyDiffers => "copy_differs",
            Self::Cancelled => "cancelled",
            Self::Busy => "busy",
            Self::NoSuchModel => "no_such_model",
            Self::InUse => "in_use",
            Self::UnexpectedFiles => "unexpected_files",
            Self::StoreFailed => "store_failed",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for Error {}
