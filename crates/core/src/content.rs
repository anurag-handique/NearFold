//! Recognises a file's type from its first bytes, for files whose name says something else.

/// Enough for every signature that is looked for.
pub const HEAD: usize = 8 * 1024;

/// A type that can be recognised with confidence, and the extensions that such files usually have.
/// The first is the one shown.
const TYPES: &[(&str, &[&str])] = &[
    ("pdf", &["pdf", "ai", "fdf"]),
    ("jpg", &["jpg", "jpeg", "jpe", "jfif", "jif", "mpo", "thm"]),
    ("png", &["png", "apng"]),
    ("gif", &["gif"]),
    ("webp", &["webp"]),
    ("bmp", &["bmp", "dib"]),
    ("docx", &["docx", "docm", "dotx", "dotm"]),
    ("xlsx", &["xlsx", "xlsm", "xltx", "xltm", "xlsb", "xlam"]),
    ("pptx", &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"]),
    ("rtf", &["rtf", "doc"]),
    ("7z", &["7z"]),
    ("rar", &["rar", "cbr"]),
    ("mp3", &["mp3", "mp2", "mpga"]),
    ("flac", &["flac"]),
    ("wav", &["wav", "wave"]),
    (
        "mp4",
        &[
            "mp4", "m4v", "m4a", "m4b", "m4r", "mov", "qt", "3gp", "3g2", "f4v",
        ],
    ),
    ("mkv", &["mkv", "mka", "mks", "mk3d", "webm"]),
    (
        "exe",
        &[
            "exe", "dll", "sys", "scr", "ocx", "cpl", "com", "drv", "efi", "mui", "ax", "pyd",
            "node", "winmd", "tlb", "acm", "xll", "msstyles", "lib",
        ],
    ),
    // Many formats are really one of these two, so they count only against a name that is clearly wrong.
    (
        "zip",
        &[
            "zip", "jar", "apk", "epub", "cbz", "docx", "docm", "dotx", "dotm", "xlsx", "xlsm",
            "xltx", "xltm", "xlsb", "xlam", "pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "odt",
            "ods", "odp", "odg", "kmz",
        ],
    ),
    ("gz", &["gz", "tgz", "svgz"]),
];
/// Plain text, which has no signature of its own.
const TEXT: &[&str] = &[
    "txt", "md", "log", "csv", "tsv", "json", "xml", "html", "htm", "css", "js", "ts", "yml",
    "yaml", "ini", "cfg", "toml", "sql", "svg", "srt",
];

/// The type found in the first bytes, or an empty text when it is not one of those above.
pub fn detect(head: &[u8]) -> &'static str {
    let found = infer::get(head).map_or("", |found| found.extension());
    TYPES
        .iter()
        .find(|(name, _)| *name == found)
        .map_or("", |(name, _)| name)
}

/// The type found, when the extension says otherwise. Unsure cases stay silent.
pub fn surprise<'a>(extension: &str, found: Option<&'a str>) -> Option<&'a str> {
    let found = found.filter(|found| !found.is_empty())?;
    let (_, usual) = TYPES.iter().find(|(name, _)| *name == found)?;
    if usual.contains(&extension) {
        return None;
    }
    let known = extension.is_empty()
        || TEXT.contains(&extension)
        || TYPES.iter().any(|(_, usual)| usual.contains(&extension));
    (known || !matches!(found, "zip" | "gz")).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_is_found_whatever_the_name() {
        assert_eq!(detect(b"%PDF-1.7\n%\xe2\xe3"), "pdf");
        assert_eq!(detect(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), "png");
        assert_eq!(detect(b"MZ\x90\0\x03\0\0\0"), "exe");
        assert_eq!(detect(b"PK\x03\x04\x14\0\0\0"), "zip");
        assert_eq!(detect(b"only words"), "");
        assert_eq!(detect(b""), "");
    }

    #[test]
    fn only_a_clear_difference_is_reported() {
        assert_eq!(surprise("txt", Some("pdf")), Some("pdf"));
        assert_eq!(surprise("", Some("pdf")), Some("pdf"));
        assert_eq!(surprise("tmp", Some("jpg")), Some("jpg"));
        assert_eq!(surprise("pdf", Some("exe")), Some("exe"));
        assert_eq!(surprise("jpg", Some("zip")), Some("zip"));
        for (extension, found) in [
            ("pdf", "pdf"),
            ("jpeg", "jpg"),
            ("docx", "zip"),
            ("m4a", "mp4"),
            ("dll", "exe"),
            // A format built on ZIP that is not listed here.
            ("vsix", "zip"),
            ("txt", ""),
        ] {
            assert_eq!(
                surprise(extension, Some(found)),
                None,
                "{extension} {found}"
            );
        }
        assert_eq!(surprise("txt", None), None);
    }
}
