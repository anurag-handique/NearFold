//! Hands text over in pieces of a bounded size and stops at the limit.

use crate::guard::{Guard, Result, Stop};
use crate::types::{Limits, Part, Place, Summary};

/// Readers start a new piece at the next natural break after this many bytes.
pub const PIECE: usize = 4 << 10;
/// A piece without a natural break, such as minified code, is cut at about this size.
pub const PIECE_MAX: usize = 16 << 10;

pub struct Out<'a> {
    pub guard: &'a Guard<'a>,
    pub summary: Summary,
    sink: &'a mut dyn FnMut(Part<'_>),
    left: usize,
}

impl<'a> Out<'a> {
    pub fn new(guard: &'a Guard<'a>, limits: &Limits, sink: &'a mut dyn FnMut(Part<'_>)) -> Self {
        Self {
            guard,
            summary: Summary::default(),
            sink,
            left: limits.output_bytes,
        }
    }

    /// Blank text is not worth a piece. Leading blanks are kept, because lines are counted from the
    /// start of the text.
    pub fn part(&mut self, place: &Place, text: &str) -> Result<()> {
        self.guard.check()?;
        let mut rest = text.trim_end();
        while !rest.is_empty() {
            let (piece, after) = rest.split_at(cut(rest, PIECE_MAX));
            let (piece, full) = if piece.len() > self.left {
                (&piece[..piece.floor_char_boundary(self.left)], true)
            } else {
                (piece, false)
            };
            if !piece.trim().is_empty() {
                self.left -= piece.len();
                self.summary.parts += 1;
                (self.sink)(Part { place, text: piece });
            }
            if full {
                return Err(Stop::Full);
            }
            rest = after;
        }
        Ok(())
    }
}

/// Where to cut `text` so that the first piece is at most `max` bytes: after a space if there is one
/// in the second half, otherwise between two characters.
fn cut(text: &str, max: usize) -> usize {
    if text.len() <= max {
        return text.len();
    }
    let end = text.floor_char_boundary(max);
    match text[..end].rfind([' ', '\t', '\n']) {
        Some(space) if space > max / 2 => space + 1,
        _ => end,
    }
}

/// Names from the file are repeated in each place, so a very long one is cut.
pub fn short(name: &str) -> String {
    const MAX: usize = 200;
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    match name.char_indices().nth(MAX) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name,
    }
}
