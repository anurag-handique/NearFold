use serde::{Deserialize, Serialize};

/// The kind of a file, told from its extension. The lists are those of `ui/src/shared/file-types.tsx`,
/// with its document types taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Videos,
    Images,
    Audio,
    Documents,
    Archives,
    Code,
    Other,
}

const VIDEOS: &str = "mp4 mkv mov avi wmv webm m4v mpg mpeg";
const IMAGES: &str = "jpg jpeg png gif bmp webp tif tiff heic svg ico avif raw psd";
const AUDIO: &str = "mp3 wav flac m4a aac ogg opus wma";
const DOCUMENTS: &str = "pdf docx doc docm dotx odt rtf xlsx xls xlsm xlsb ods csv tsv pptx ppt pptm \
                         ppsx odp txt md log";
const ARCHIVES: &str = "zip rar 7z tar gz bz2 xz iso cab";
const CODE: &str = "c h cpp hpp cs java kt py js jsx mjs ts tsx rs go rb php swift sql sh ps1 bat cmd \
                    html css scss vue json yml yaml toml xml ini cfg conf env gradle properties";

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Videos,
        Self::Images,
        Self::Audio,
        Self::Documents,
        Self::Archives,
        Self::Code,
        Self::Other,
    ];

    /// `extension` as the index keeps it: lower case, without the dot.
    pub fn of(extension: &str) -> Self {
        [
            (VIDEOS, Self::Videos),
            (IMAGES, Self::Images),
            (AUDIO, Self::Audio),
            (DOCUMENTS, Self::Documents),
            (ARCHIVES, Self::Archives),
            (CODE, Self::Code),
        ]
        .into_iter()
        .find(|(list, _)| {
            list.split_ascii_whitespace()
                .any(|known| known == extension)
        })
        .map_or(Self::Other, |(_, category)| category)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Videos => "Videos",
            Self::Images => "Images",
            Self::Audio => "Audio",
            Self::Documents => "Documents",
            Self::Archives => "Archives",
            Self::Code => "Code and configuration",
            Self::Other => "Other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_comes_from_the_extension() {
        assert_eq!(Category::of("mkv"), Category::Videos);
        assert_eq!(Category::of("pdf"), Category::Documents);
        assert_eq!(Category::of("rs"), Category::Code);
        assert_eq!(Category::of(""), Category::Other);
        assert_eq!(Category::of("p"), Category::Other);
    }
}
