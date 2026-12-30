//! PowerPoint files: each slide in the order of the show, then its speaker notes.

use crate::guard::{Result, Source};
use crate::out::{Out, PIECE_MAX, short};
use crate::package::{MAX_RECORDS, Package};
use crate::types::{Limits, Place, Reason};
use crate::xml::{Node, Xml};
use std::collections::HashSet;
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut package = Package::open(source, limits, out.guard)?;
    let main = package.main_part("presentation")?;
    let relations = package.relations(&main)?;
    let slides = slide_ids(package.small_xml(&main)?.ok_or(Reason::Damaged)?)?;
    let mut seen = HashSet::new();
    for (number, id) in (1..).zip(slides) {
        let Some(relation) = relations.get(&id) else {
            out.summary.skipped += 1;
            continue;
        };
        if !seen.insert(relation.path.as_str()) {
            continue;
        }
        let mut title = None;
        let result = slide(&mut package, &relation.path, number, &mut title, out);
        if !package.tolerate(result)? {
            out.summary.skipped += 1;
        }
        let result = notes(&mut package, &relation.path, number, title, out);
        if !package.tolerate(result)? {
            out.summary.skipped += 1;
        }
    }
    Ok(())
}

fn slide_ids(mut xml: Xml<'_>) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    loop {
        match xml.next()? {
            Node::Open(tag) if tag.name() == "sldId" => {
                // An ID that is missing still counts as a slide, so the numbers after it stay right.
                ids.push(tag.relation().unwrap_or_default());
                if ids.len() > MAX_RECORDS {
                    return Err(Reason::Hostile.into());
                }
            }
            Node::End => return Ok(ids),
            _ => {}
        }
    }
}

fn slide<R: Read + Seek>(
    package: &mut Package<'_, R>,
    path: &str,
    number: u64,
    title: &mut Option<String>,
    out: &mut Out<'_>,
) -> Result<()> {
    let xml = package.xml(path)?.ok_or(Reason::Damaged)?;
    let found = shapes(xml, |role| role != "sldNum")?;
    *title = found.title;
    let place = Place::Slide {
        number,
        title: title.clone(),
        notes: false,
    };
    out.part(&place, found.text.trim_start())
}

fn notes<R: Read + Seek>(
    package: &mut Package<'_, R>,
    slide: &str,
    number: u64,
    title: Option<String>,
    out: &mut Out<'_>,
) -> Result<()> {
    let relations = package.relations(slide)?;
    let Some(relation) = relations.values().find(|r| r.kind == "notesSlide") else {
        return Ok(());
    };
    let xml = package.xml(&relation.path)?.ok_or(Reason::Damaged)?;
    // The other boxes on a notes page repeat the slide number, date and header.
    let found = shapes(xml, |role| role == "body")?;
    let place = Place::Slide {
        number,
        title,
        notes: true,
    };
    out.part(&place, found.text.trim_start())
}

struct Found {
    text: String,
    title: Option<String>,
}

/// More text than this on one slide is not a slide.
const MAX_SLIDE: usize = 64 * PIECE_MAX;

/// Reads the shapes whose placeholder role is `wanted`. A shape without a role has an empty one.
fn shapes(mut xml: Xml<'_>, wanted: impl Fn(&str) -> bool) -> Result<Found> {
    let mut text = String::new();
    let mut title = None;
    let mut role = String::new();
    let mut shape_start = 0;
    let mut in_text = false;
    let mut in_cell = false;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "sp" | "graphicFrame" => {
                    role.clear();
                    shape_start = text.len();
                }
                // Comes before the text of its shape. Without a type it is ordinary content.
                "ph" => role = tag.get("type").unwrap_or_else(|| "obj".to_owned()),
                "t" => in_text = wanted(&role),
                "tc" => in_cell = true,
                "br" => text.push(if in_cell { ' ' } else { '\n' }),
                // A second copy for old programs.
                "Fallback" => xml.skip()?,
                _ => {}
            },
            Node::Text(piece) if in_text => {
                text.push_str(&piece);
                if text.len() > MAX_SLIDE {
                    return Err(Reason::Hostile.into());
                }
            }
            Node::Text(_) => {}
            Node::Close(name) => match name.as_str() {
                "t" => in_text = false,
                "p" if in_cell => text.push(' '),
                "p" if !text.is_empty() && !text.ends_with('\n') => text.push('\n'),
                "tc" => {
                    in_cell = false;
                    text.truncate(text.trim_end_matches(' ').len());
                    text.push('\t');
                }
                "tr" => {
                    text.truncate(text.trim_end_matches('\t').len());
                    text.push('\n');
                }
                "sp" if title.is_none() && matches!(role.as_str(), "title" | "ctrTitle") => {
                    let own = short(&text[shape_start..]);
                    title = (!own.is_empty()).then_some(own);
                }
                _ => {}
            },
            Node::End => return Ok(Found { text, title }),
        }
    }
}
