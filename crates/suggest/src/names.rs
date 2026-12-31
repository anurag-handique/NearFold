//! Which names can be used on Windows and Linux alike.

use std::fmt;

/// Leaves room for " (2)", which the organiser adds when a name is taken. Linux allows 255 bytes.
const MAX_BYTES: usize = 200;
const MAX_FOLDER_CHARS: usize = 60;
/// Without the ending.
const MAX_STEM_CHARS: usize = 80;

/// Why a folder cannot get a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameProblem {
    /// Empty, too long, or not allowed on Windows or Linux.
    NotAllowed,
    /// Another proposed folder beside it has this name. Capital letters make no difference.
    Taken,
}

impl fmt::Display for NameProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotAllowed => "not_allowed",
            Self::Taken => "taken",
        })
    }
}

impl std::error::Error for NameProblem {}

/// One name, never a path.
pub fn is_folder_name(name: &str) -> bool {
    name.chars().count() <= MAX_FOLDER_CHARS && is_safe(name)
}

/// Joins the words of a new name and keeps the ending of the old one exactly.
pub fn file_name(stem: &str, old: &str) -> Option<String> {
    let name = format!("{stem}{}", ending(old)?);
    (stem.chars().count() <= MAX_STEM_CHARS && is_safe(&name)).then_some(name)
}

/// With its dot, and with both parts of ".tar.gz".
fn ending(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    let before = &name[..dot];
    let start = match before.rfind('.') {
        Some(first) if before[first..].eq_ignore_ascii_case(".tar") => first,
        _ => dot,
    };
    Some(&name[start..])
}

fn is_safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_BYTES
        && !name.starts_with(['.', ' ', '~'])
        && !name.ends_with(['.', ' '])
        && !name.chars().any(is_forbidden)
        && !is_reserved(name)
}

fn is_forbidden(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        // Invisible, or turning the direction of the text, so that a name looks like another one. The two
        // joiners U+200C and U+200D stay, because Hindi needs them.
        || matches!(letter, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}')
}

/// Windows keeps these for devices, with any ending.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    ["COM", "LPT"].iter().any(|device| {
        stem.strip_prefix(device).is_some_and(|number| {
            let mut letters = number.chars();
            matches!(letters.next(), Some('0'..='9' | '¹' | '²' | '³')) && letters.next().is_none()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_that_work_on_both_systems() {
        for name in [
            "Invoices",
            "Home & garden",
            "2025",
            "चालान",
            "क्\u{200d}ष",
            "Console",
            "COM10",
        ] {
            assert!(is_folder_name(name), "{name}");
        }
        for name in [
            "",
            " ",
            ".",
            "..",
            ".hidden",
            "a/b",
            "a\\b",
            "C:",
            "a.",
            "a ",
            " a",
            "nul",
            "NUL.txt",
            "com1",
            "LPT³",
            "con .x",
            "a\nb",
            "a\u{202e}b",
            "a\u{200b}b",
            "what?",
            "~$a",
        ] {
            assert!(!is_folder_name(name), "{name:?}");
        }
        assert!(!is_folder_name(&"a".repeat(61)));
    }

    #[test]
    fn the_ending_never_changes() {
        let name = |old| file_name("New", old);
        assert_eq!(name("a.PDF").as_deref(), Some("New.PDF"));
        assert_eq!(name("a.b.docx").as_deref(), Some("New.docx"));
        assert_eq!(name("a.pdf.zip").as_deref(), Some("New.zip"));
        assert_eq!(name("a.tar.gz").as_deref(), Some("New.tar.gz"));
        assert_eq!(name("README"), None);
        assert_eq!(file_name("Con", "a.pdf"), None);
        assert_eq!(file_name(&"a".repeat(81), "a.pdf"), None);
    }
}
