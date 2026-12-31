use crate::Error;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::str::FromStr;

/// A SHA-256 checksum. It also identifies a model in the store.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Checksum([u8; 32]);

/// Accepts what download pages show: 64 hexadecimal digits in either case, with or without `sha256:`
/// in front and spaces around.
impl FromStr for Checksum {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let text = text.trim().as_bytes();
        let digits = match text.split_at_checked(7) {
            Some((name, rest)) if name.eq_ignore_ascii_case(b"sha256:") => rest.trim_ascii(),
            _ => text,
        };
        let digit = |byte: u8| char::from(byte).to_digit(16).ok_or(Error::InvalidChecksum);
        if digits.len() != 64 {
            return Err(Error::InvalidChecksum);
        }
        let mut bytes = [0; 32];
        for (byte, pair) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
        }
        Ok(Self(bytes))
    }
}

impl TryFrom<String> for Checksum {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        text.parse()
    }
}

impl From<Checksum> for String {
    fn from(checksum: Checksum) -> Self {
        checksum.to_string()
    }
}

impl fmt::Display for Checksum {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl fmt::Debug for Checksum {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

#[derive(Default)]
pub struct Calculator(Sha256);

impl Calculator {
    pub fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish(self) -> Checksum {
        Checksum(self.0.finalize().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from the SHA-256 standard.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn calculates_the_published_example() {
        let mut calculator = Calculator::default();
        calculator.add(b"a");
        calculator.add(b"bc");
        assert_eq!(calculator.finish().to_string(), ABC);
    }

    #[test]
    fn reads_the_usual_ways_to_write_one() {
        let expected: Checksum = ABC.parse().unwrap();
        for text in [
            format!("  {ABC}\n"),
            ABC.to_uppercase(),
            format!("sha256:{ABC}"),
            format!("SHA256: {ABC}"),
        ] {
            assert_eq!(text.parse(), Ok(expected));
        }
        for text in [
            "",
            "sha256:",
            &ABC[1..],
            &format!("{ABC}0"),
            &format!("..{}", &ABC[2..]),
            &format!("+{}", &ABC[1..]),
            &"é".repeat(32),
        ] {
            assert_eq!(text.parse::<Checksum>(), Err(Error::InvalidChecksum));
        }
    }
}
