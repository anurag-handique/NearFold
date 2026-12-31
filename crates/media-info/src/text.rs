//! Text out of the file, in the encodings that tags use.

/// One line without characters that are invisible or change the reading order. `None` if nothing is left.
pub fn clean(text: &str, most: usize) -> Option<String> {
    let mut out = String::new();
    let mut letters = 0;
    let mut space = false;
    for letter in text.chars() {
        if letter.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if is_invisible(letter) {
            continue;
        }
        if letters >= most {
            out.push('…');
            break;
        }
        if std::mem::take(&mut space) {
            out.push(' ');
            letters += 1;
        }
        out.push(letter);
        letters += 1;
    }
    (!out.is_empty()).then_some(out)
}

/// The joiners U+200C and U+200D stay, because Hindi and other languages are written with them.
fn is_invisible(letter: char) -> bool {
    letter.is_control()
        || matches!(letter,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Up to the first zero.
pub fn utf8(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&byte| byte == 0);
    String::from_utf8_lossy(&bytes[..end.unwrap_or(bytes.len())]).into_owned()
}

/// UTF-8 if it is valid, otherwise the Western European letters that old programs used.
pub fn unmarked(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&byte| byte == 0);
    let bytes = &bytes[..end.unwrap_or(bytes.len())];
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => latin1(bytes),
    }
}

pub fn latin1(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| char::from(byte))
        .take_while(|&letter| letter != '\0')
        .collect()
}

pub fn utf16(bytes: &[u8], big_endian: bool) -> String {
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| match big_endian {
            true => u16::from_be_bytes(pair),
            false => u16::from_le_bytes(pair),
        })
        .take_while(|&unit| unit != 0);
    char::decode_utf16(units)
        .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_become_one_plain_line() {
        assert_eq!(clean(" a\r\n\tb\u{0} ", 9).as_deref(), Some("a b"));
        assert_eq!(
            clean("gpj\u{202e}.exe\u{200b}", 9).as_deref(),
            Some("gpj.exe")
        );
        assert_eq!(clean("\u{202e} \n", 9), None);
        assert_eq!(clean("abcdef", 3).as_deref(), Some("abc…"));
        assert_eq!(clean("abc ", 3).as_deref(), Some("abc"));
        assert_eq!(clean("क्\u{200d}ष", 9).as_deref(), Some("क्\u{200d}ष"));
    }

    #[test]
    fn encodings() {
        assert_eq!(latin1(b"caf\xe9\0x"), "café");
        assert_eq!(unmarked(b"caf\xe9"), "café");
        assert_eq!(unmarked("गीत".as_bytes()), "गीत");
        assert_eq!(utf16(&[0x17, 0x09, 0, 0, 1, 1], false), "ग");
        assert_eq!(utf16(&[0x09, 0x17, 0xd8, 0, 7], true), "ग\u{fffd}");
    }
}
