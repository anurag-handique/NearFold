//! `.ppt`: a tree of records. Each save adds to the end of the file, so a list of positions says
//! which copy of a slide is the current one.

use super::{Bytes, Ole, latin1, utf16};
use crate::guard::{Result, Source};
use crate::out::{Out, PIECE_MAX, short};
use crate::package::MAX_RECORDS;
use crate::types::{Limits, Place, Reason};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

const DOCUMENT: u16 = 0x03e8;
const SLIDE_LIST: u16 = 0x0ff0;
const SLIDE_PLACE: u16 = 0x03f3;
const TEXT_KIND: u16 = 0x0f9f;
const TEXT_WIDE: u16 = 0x0fa0;
const TEXT_NARROW: u16 = 0x0fa8;
const TEXT_FROM_LIST: u16 = 0x0f9e;

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut ole = Ole::open(source, limits, out.guard)?;
    if !ole.has("PowerPoint Document") {
        return Err(Reason::WrongType.into());
    }
    let user = ole.stream("Current User")?;
    let user = Bytes(&user);
    match user.u32(12).unwrap_or_default() {
        0xe391_c05f => {}
        0xf3d1_c4df => return Err(Reason::PasswordProtected.into()),
        // PowerPoint 95, or a file made for both 95 and 97.
        _ => return Err(Reason::Unsupported.into()),
    }
    let stream = ole.stream("PowerPoint Document")?;
    let stream = Bytes(&stream);
    let (places, document) = places(stream, user.size(16)?)?;
    let at = *places.get(&document).ok_or(Reason::Damaged)?;
    let (slides, notes) = lists(stream, at, out)?;

    for (number, slide) in (1..).zip(&slides) {
        out.guard.check()?;
        let mut title = None;
        let mut notes_id = 0;
        let result = shapes(stream, &places, slide).and_then(|found| {
            notes_id = found.notes_id;
            title = found.title;
            let place = Place::Slide {
                number,
                title: title.clone(),
                notes: false,
            };
            out.part(&place, found.text.trim_start())
        });
        tolerate(result, out)?;
        let Some(notes) = notes
            .iter()
            .find(|notes| notes_id != 0 && notes.id == notes_id)
        else {
            continue;
        };
        let result = shapes(stream, &places, notes).and_then(|found| {
            let place = Place::Slide {
                number,
                title,
                notes: true,
            };
            out.part(&place, found.notes.trim_start())
        });
        tolerate(result, out)?;
    }
    Ok(())
}

fn tolerate(result: Result<()>, out: &mut Out<'_>) -> Result<()> {
    match result {
        Err(stop) if stop == Reason::Damaged.into() => {
            out.summary.skipped += 1;
            Ok(())
        }
        result => result,
    }
}

struct Record<'b> {
    kind: u16,
    /// Tells apart records of one kind.
    instance: u16,
    data: Bytes<'b>,
    /// The next record. For a record that holds others, that is the first one inside.
    next: usize,
    end: usize,
}

fn record(stream: Bytes<'_>, at: usize) -> Result<Record<'_>> {
    let head = stream.u16(at)?;
    let kind = stream.u16(at + 2)?;
    let length = stream.size(at + 4)?;
    let data = Bytes(stream.slice(at + 8, length)?);
    let end = at + 8 + length;
    Ok(Record {
        kind,
        instance: head >> 4,
        data,
        next: if holds_records(kind) { at + 8 } else { end },
        end,
    })
}

/// The records on the way to a text. Others can hold records too, but they also have a mark for that
/// which some records of PowerPoint 2007 set wrongly.
fn holds_records(kind: u16) -> bool {
    // The document, slides, notes, slide lists, drawings, groups, shapes and text boxes.
    matches!(
        kind,
        DOCUMENT | 0x03ee | 0x03f0 | SLIDE_LIST | 0x040c | 0xf002..=0xf004 | 0xf00d
    )
}

/// Where the current copy of each numbered record is, and the number of the document itself.
fn places(stream: Bytes<'_>, last_save: usize) -> Result<(HashMap<u32, usize>, u32)> {
    let mut places = HashMap::new();
    let mut document = None;
    let mut seen = HashSet::new();
    let mut save = last_save;
    // From the newest save back to the first one. The newest place of each record counts.
    while save != 0 || document.is_none() {
        let record_ = record(stream, save)?;
        if record_.kind != 0x0ff5 || !seen.insert(save) {
            return Err(Reason::Damaged.into());
        }
        let edit = record_.data;
        // Only encrypted files have this last field filled.
        if edit.0.len() >= 32 && edit.u32(28)? != 0 {
            return Err(Reason::PasswordProtected.into());
        }
        document.get_or_insert(edit.u32(16)?);
        let list = record(stream, edit.size(12)?)?;
        if list.kind != 0x1772 {
            return Err(Reason::Damaged.into());
        }
        let mut at = 0;
        while at < list.data.0.len() {
            let head = list.data.u32(at)?;
            at += 4;
            for index in 0..head >> 20 {
                let place = list.data.size(at)?;
                places.entry((head & 0xf_ffff) + index).or_insert(place);
                at += 4;
            }
            if places.len() > MAX_RECORDS {
                return Err(Reason::Hostile.into());
            }
        }
        save = edit.size(8)?;
    }
    Ok((places, document.ok_or(Reason::Damaged)?))
}

#[derive(Default)]
struct Slide {
    place: u32,
    id: u32,
    /// Titles and body texts are often kept here, and the slide only refers to them.
    texts: Vec<(u32, String)>,
}

/// The slides in the order of the show, and the notes pages.
fn lists(stream: Bytes<'_>, at: usize, out: &Out<'_>) -> Result<(Vec<Slide>, Vec<Slide>)> {
    let document = record(stream, at)?;
    if document.kind != DOCUMENT {
        return Err(Reason::Damaged.into());
    }
    let (mut slides, mut notes) = (Vec::new(), Vec::new());
    let mut at = document.next;
    let mut kind = 0;
    let mut current = None;
    while at < document.end {
        out.guard.check()?;
        let item = record(stream, at)?;
        at = item.next;
        match item.kind {
            SLIDE_LIST => current = Some(item.instance),
            SLIDE_PLACE => {
                let slide = Slide {
                    place: item.data.u32(0)?,
                    id: item.data.u32(12)?,
                    texts: Vec::new(),
                };
                match current {
                    Some(0) => slides.push(slide),
                    Some(2) => notes.push(slide),
                    _ => {}
                }
            }
            TEXT_KIND => kind = item.data.u32(0)?,
            TEXT_WIDE | TEXT_NARROW if current == Some(0) => {
                if let Some(slide) = slides.last_mut() {
                    slide.texts.push((kind, text(&item)));
                }
            }
            _ => {}
        }
        if slides.len() + notes.len() > MAX_RECORDS {
            return Err(Reason::Hostile.into());
        }
    }
    Ok((slides, notes))
}

fn text(item: &Record<'_>) -> String {
    let text = if item.kind == TEXT_WIDE {
        utf16(item.data.0)
    } else {
        latin1(item.data.0)
    };
    text.chars()
        .filter_map(|character| match character {
            '\r' | '\u{b}' => Some('\n'),
            '\t' => Some('\t'),
            character if character.is_control() => None,
            character => Some(character),
        })
        .collect()
}

#[derive(Default)]
struct Found {
    text: String,
    notes: String,
    title: Option<String>,
    notes_id: u32,
}

/// More text than this on one slide is not a slide.
const MAX_SLIDE: usize = 64 * PIECE_MAX;

/// Reads the texts of one slide or notes page in the order of its shapes.
fn shapes(stream: Bytes<'_>, places: &HashMap<u32, usize>, slide: &Slide) -> Result<Found> {
    let at = *places.get(&slide.place).ok_or(Reason::Damaged)?;
    let page = record(stream, at)?;
    let mut found = Found::default();
    let mut used = HashSet::new();
    let mut kind = 0;
    let mut at = page.next;
    while at < page.end {
        let item = record(stream, at)?;
        at = item.next;
        match item.kind {
            // The slide's own settings.
            0x03ef => found.notes_id = item.data.u32(16)?,
            TEXT_KIND => kind = item.data.u32(0)?,
            TEXT_WIDE | TEXT_NARROW => found.add(kind, &text(&item))?,
            TEXT_FROM_LIST => {
                let index = item.data.size(0)?;
                if let Some((kind, text)) = slide.texts.get(index)
                    && used.insert(index)
                {
                    found.add(*kind, text)?;
                }
            }
            _ => {}
        }
    }
    for (index, (kind, text)) in slide.texts.iter().enumerate() {
        if !used.contains(&index) {
            found.add(*kind, text)?;
        }
    }
    Ok(found)
}

impl Found {
    fn add(&mut self, kind: u32, text: &str) -> Result<()> {
        let text = text.trim();
        // A lone star stands for the slide number, the date or the footer.
        if text.is_empty() || text == "*" {
            return Ok(());
        }
        if self.text.len() + self.notes.len() + text.len() > MAX_SLIDE {
            return Err(Reason::Hostile.into());
        }
        // 0 is a title, 6 a title in the middle, and 2 the text of a notes page.
        if matches!(kind, 0 | 6) && self.title.is_none() {
            self.title = Some(short(text));
        }
        let texts = if kind == 2 {
            &mut self.notes
        } else {
            &mut self.text
        };
        texts.push_str(text);
        texts.push('\n');
        Ok(())
    }
}
