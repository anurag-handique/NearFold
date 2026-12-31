//! Reads the start of a GGUF file: its licence and name, and whether the file is long enough.
//!
//! Every number in the file is a claim. Nothing is allocated or skipped before it was compared with
//! the size of the file.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

/// Real headers are a few tens of MB at most, nearly all of it the word list.
const MAX_HEADER: u64 = 256 << 20;
const MAX_ENTRIES: u64 = 65_536;
const MAX_TENSORS: u64 = 1 << 20;
/// Longer texts are skipped, and count as not given.
const MAX_TEXT: u64 = 4096;
const MAX_SHOWN: usize = 200;

/// What the model file says about its licence. It is a claim by whoever made the file: nobody checked
/// it. `Display` says "unknown" when the file says nothing.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Licence {
    /// Usually an SPDX name such as `apache-2.0`, or `other`.
    pub id: Option<String>,
    pub name: Option<String>,
    /// Show it as text. Nearfold does not open it.
    pub link: Option<String>,
}

impl Licence {
    pub fn is_unknown(&self) -> bool {
        self.id.is_none() && self.name.is_none() && self.link.is_none()
    }
}

impl fmt::Display for Licence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = [&self.id, &self.name, &self.link].into_iter().flatten();
        formatter.write_str(parts.next().map_or("unknown", |part| part))?;
        parts.try_for_each(|part| write!(formatter, ", {part}"))
    }
}

/// Leaves the text out, because it comes from the file.
impl fmt::Debug for Licence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(if self.is_unknown() {
            "unknown"
        } else {
            "given"
        })
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub title: Option<String>,
    pub licence: Licence,
}

pub fn read(input: impl Read + Seek) -> Result<Header> {
    let mut input = Input::new(input)?;
    if input.size < 4 || &input.bytes::<4>()? != b"GGUF" {
        return Err(Error::NotAModel);
    }
    // Version 1 has another layout. A file for the other byte order shows up as a huge version.
    if !matches!(input.u32()?, 2 | 3) {
        return Err(Error::Unsupported);
    }
    let (tensors, entries) = (input.u64()?, input.u64()?);
    if tensors > MAX_TENSORS || entries > MAX_ENTRIES {
        return Err(Error::Damaged);
    }
    if tensors == 0 {
        return Err(Error::Unsupported);
    }

    let mut wanted = Wanted::default();
    for _ in 0..entries {
        let key = input.text()?.ok_or(Error::Damaged)?;
        let kind = input.u32()?;
        let slot = match key.as_str() {
            "general.name" => &mut wanted.title,
            "general.license" => &mut wanted.licence,
            "general.license.name" => &mut wanted.licence_name,
            "general.license.link" => &mut wanted.licence_link,
            "general.alignment" if kind == UINT32 => {
                set(&mut wanted.alignment, input.u32()?)?;
                continue;
            }
            "split.count" if kind == UINT16 => {
                set(&mut wanted.parts, u16::from_le_bytes(input.bytes()?))?;
                continue;
            }
            _ => {
                input.skip_value(kind)?;
                continue;
            }
        };
        if kind == STRING {
            set(slot, input.text()?)?;
        } else {
            input.skip_value(kind)?;
        }
    }
    if wanted.parts.is_some_and(|parts| parts > 1) {
        return Err(Error::Unsupported);
    }

    let mut last_start = 0;
    for _ in 0..tensors {
        let name = input.u64()?;
        input.skip(name)?;
        let dimensions = input.u32()?;
        if dimensions > 4 {
            return Err(Error::Damaged);
        }
        // The sizes, 8 bytes each, and the number type.
        input.skip(u64::from(dimensions) * 8 + 4)?;
        last_start = last_start.max(input.u64()?);
    }
    let alignment = u64::from(wanted.alignment.unwrap_or(32));
    if !alignment.is_power_of_two() {
        return Err(Error::Damaged);
    }
    let data = input.position.next_multiple_of(alignment);
    if data
        .checked_add(last_start)
        .is_none_or(|start| start >= input.size)
    {
        return Err(Error::Incomplete);
    }
    Ok(Header {
        title: shown(wanted.title),
        licence: Licence {
            id: shown(wanted.licence),
            name: shown(wanted.licence_name),
            link: shown(wanted.licence_link),
        },
    })
}

/// The outer `Option` is whether the file has the entry, the inner one whether it is usable.
#[derive(Default)]
struct Wanted {
    title: Option<Option<String>>,
    licence: Option<Option<String>>,
    licence_name: Option<Option<String>>,
    licence_link: Option<Option<String>>,
    alignment: Option<u32>,
    parts: Option<u16>,
}

/// With two answers to one question, another program may believe the other one.
fn set<T>(slot: &mut Option<T>, value: T) -> Result<()> {
    match slot.replace(value) {
        None => Ok(()),
        Some(_) => Err(Error::Damaged),
    }
}

fn shown(text: Option<Option<String>>) -> Option<String> {
    clean(&text??)
}

/// One line of text for the screen, without characters that are invisible or change the reading order.
/// `None` if nothing is left.
pub fn clean(text: &str) -> Option<String> {
    let visible: String = text
        .chars()
        .map(|letter| if letter.is_whitespace() { ' ' } else { letter })
        .filter(|&letter| {
            !letter.is_control()
                && !matches!(letter,
                    '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
                    | '\u{e0000}'..='\u{e007f}')
        })
        .collect();
    let line = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut short: String = line.chars().take(MAX_SHOWN).collect();
    if short.len() < line.len() {
        short.push('…');
    }
    (!short.is_empty()).then_some(short)
}

const UINT16: u32 = 2;
const UINT32: u32 = 4;
const STRING: u32 = 8;
const ARRAY: u32 = 9;

/// Bytes of one value with a fixed size.
fn width(kind: u32) -> Option<u64> {
    match kind {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

struct Input<R> {
    inner: BufReader<R>,
    position: u64,
    size: u64,
}

impl<R: Read + Seek> Input<R> {
    fn new(mut inner: R) -> Result<Self> {
        let size = inner
            .seek(SeekFrom::End(0))
            .map_err(|_| Error::Unreadable)?;
        inner.rewind().map_err(|_| Error::Unreadable)?;
        Ok(Self {
            inner: BufReader::with_capacity(64 << 10, inner),
            position: 0,
            size,
        })
    }

    /// Call before reading or skipping `count` bytes.
    fn advance(&mut self, count: u64) -> Result<()> {
        if count > self.size - self.position {
            return Err(Error::Incomplete);
        }
        self.position += count;
        if self.position > MAX_HEADER {
            return Err(Error::Damaged);
        }
        Ok(())
    }

    fn fill(&mut self, out: &mut [u8]) -> Result<()> {
        self.advance(out.len() as u64)?;
        self.inner
            .read_exact(out)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEof => Error::Incomplete,
                _ => Error::Unreadable,
            })
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.fill(&mut bytes)?;
        Ok(bytes)
    }

    fn u32(&mut self) -> Result<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64> {
        self.bytes().map(u64::from_le_bytes)
    }

    fn skip(&mut self, count: u64) -> Result<()> {
        self.advance(count)?;
        // At most `MAX_HEADER`, because `advance` accepted it.
        self.inner
            .seek_relative(count as i64)
            .map_err(|_| Error::Unreadable)
    }

    /// `None` for text that is too long or not UTF-8.
    fn text(&mut self) -> Result<Option<String>> {
        let length = self.u64()?;
        if length > MAX_TEXT {
            self.skip(length)?;
            return Ok(None);
        }
        let mut bytes = vec![0; length as usize];
        self.fill(&mut bytes)?;
        Ok(String::from_utf8(bytes).ok())
    }

    fn skip_value(&mut self, kind: u32) -> Result<()> {
        if let Some(width) = width(kind) {
            return self.skip(width);
        }
        match kind {
            STRING => {
                let length = self.u64()?;
                self.skip(length)
            }
            ARRAY => {
                let (kind, count) = (self.u32()?, self.u64()?);
                if let Some(width) = width(kind) {
                    return self.skip(count.checked_mul(width).ok_or(Error::Damaged)?);
                }
                // Lists inside lists are allowed on paper. llama.cpp refuses them too.
                if kind != STRING {
                    return Err(Error::Damaged);
                }
                // Each text takes at least the 8 bytes of its length, so this ends at the limits.
                for _ in 0..count {
                    let length = self.u64()?;
                    self.skip(length)?;
                }
                Ok(())
            }
            _ => Err(Error::Damaged),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_text_is_one_plain_line() {
        assert_eq!(clean(" a\r\n\tb\u{0} ").as_deref(), Some("a b"));
        assert_eq!(clean("MIT\u{202e}LPG\u{200b}").as_deref(), Some("MITLPG"));
        assert_eq!(clean("\u{202e} \n"), None);
        assert_eq!(clean(&"é".repeat(500)).unwrap().chars().count(), 201);
    }
}
