//! Word files: the main text under its headings, then headers, footers, notes and comments.

use crate::guard::{Result, Source};
use crate::out::{Out, PIECE, PIECE_MAX, short};
use crate::package::{MAX_RECORDS, Package};
use crate::types::{Limits, NoteKind, Place, Reason};
use crate::xml::{Node, Xml};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

pub fn read<R: Read + Seek>(
    source: Source<'_, R>,
    limits: &Limits,
    out: &mut Out<'_>,
) -> Result<()> {
    let mut package = Package::open(source, limits, out.guard)?;
    let main = package.main_part("document")?;
    let relations = package.relations(&main)?;
    let styles = relations.values().find(|r| r.kind == "styles");
    let headings = match styles.map(|styles| package.small_xml(&styles.path)) {
        // Without its styles the text is still worth having.
        None | Some(Ok(None)) => HashSet::new(),
        Some(Ok(Some(xml))) => heading_styles(xml)?,
        Some(Err(stop)) => return Err(stop),
    };
    let xml = package.xml(&main)?.ok_or(Reason::Damaged)?;
    story(
        xml,
        out,
        Some(&headings),
        Place::Section {
            heading: None,
            paragraph: 1,
        },
    )?;

    let mut notes: Vec<_> = relations
        .into_values()
        .filter_map(|relation| {
            let kind = match relation.kind.as_str() {
                "header" => NoteKind::Header,
                "footer" => NoteKind::Footer,
                "footnotes" => NoteKind::Footnote,
                "endnotes" => NoteKind::Endnote,
                "comments" => NoteKind::Comment,
                _ => return None,
            };
            Some((relation.path, kind))
        })
        .collect();
    // The same order every time, and each file once.
    notes.sort_by(|a, b| a.0.cmp(&b.0));
    notes.dedup_by(|a, b| a.0 == b.0);
    for (path, kind) in notes {
        let result = match package.xml(&path) {
            Ok(Some(xml)) => story(xml, out, None, Place::Note(kind)),
            Ok(None) => Err(Reason::Damaged.into()),
            Err(stop) => Err(stop),
        };
        if !package.tolerate(result)? {
            out.summary.skipped += 1;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Style {
    parent: Option<String>,
    /// Whether this style itself says that it is a heading.
    heading: Option<bool>,
}

/// The IDs of the styles that make a paragraph a heading.
fn heading_styles(mut xml: Xml<'_>) -> Result<HashSet<String>> {
    let mut styles: HashMap<String, Style> = HashMap::new();
    let mut id = String::new();
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "style" => {
                    id = tag.get("styleId").unwrap_or_default();
                    styles.insert(id.clone(), Style::default());
                    if styles.len() > MAX_RECORDS {
                        return Err(Reason::Hostile.into());
                    }
                }
                name @ ("name" | "basedOn" | "outlineLvl") => {
                    let (Some(value), Some(style)) = (tag.get("val"), styles.get_mut(&id)) else {
                        continue;
                    };
                    match name {
                        // Word stores the built-in names in English in every language.
                        "name" if is_heading_name(&value) => style.heading = Some(true),
                        "name" => {}
                        "basedOn" => style.parent = Some(value),
                        _ => style.heading = Some(is_heading_level(&value)),
                    }
                }
                _ => {}
            },
            Node::End => break,
            _ => {}
        }
    }
    let is_heading = |id: &String| {
        let mut id = id;
        // Styles can point at each other in a circle.
        for _ in 0..20 {
            let Some(style) = styles.get(id) else { break };
            if let Some(heading) = style.heading {
                return heading;
            }
            let Some(parent) = &style.parent else { break };
            id = parent;
        }
        false
    };
    Ok(styles.keys().filter(|id| is_heading(id)).cloned().collect())
}

fn is_heading_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == "title"
        || name
            .strip_prefix("heading ")
            .is_some_and(|level| level.parse::<u8>().is_ok())
}

/// Levels 0 to 8 are headings; 9 means ordinary text.
fn is_heading_level(value: &str) -> bool {
    value.parse::<u8>().is_ok_and(|level| level < 9)
}

/// A paragraph being read. They nest, because a text box sits inside a paragraph.
#[derive(Default)]
struct Paragraph {
    text: String,
    heading: bool,
    number: u64,
}

/// Puts paragraphs together under their headings. Used for both generations of the format.
pub struct Story<'o, 'a> {
    out: &'o mut Out<'a>,
    place: Place,
    /// Finished paragraphs of the current section.
    pending: String,
    /// The number of the first paragraph in `pending`.
    first: u64,
}

impl<'o, 'a> Story<'o, 'a> {
    pub fn new(out: &'o mut Out<'a>, place: Place) -> Self {
        Self {
            out,
            place,
            pending: String::new(),
            first: 1,
        }
    }

    pub fn add(&mut self, text: &str, number: u64) {
        if self.pending.is_empty() {
            self.first = number;
        }
        self.pending.push_str(text);
    }

    /// Ends a paragraph that is not inside a table.
    pub fn paragraph(&mut self, text: &str, number: u64, is_heading: bool) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        if is_heading {
            self.flush()?;
            if let Place::Section { heading, .. } = &mut self.place {
                *heading = Some(short(text));
            }
        }
        self.add(text, number);
        self.pending.push('\n');
        self.flush_if_long()
    }

    /// Ends a paragraph inside a table. The cells of one row stay on one line.
    pub fn cell_paragraph(&mut self, text: &str, number: u64) -> Result<()> {
        let text = text.trim();
        if !text.is_empty() {
            self.add(text, number);
            self.pending.push(' ');
        }
        // A row is cut only when it is far too long for one piece.
        if self.pending.len() > 4 * PIECE_MAX {
            self.flush()?;
        }
        Ok(())
    }

    pub fn end_cell(&mut self) {
        if !self.pending.is_empty() {
            self.pending
                .truncate(self.pending.trim_end_matches(' ').len());
            self.pending.push('\t');
        }
    }

    pub fn end_row(&mut self) -> Result<()> {
        self.pending.truncate(self.pending.trim_end().len());
        if !self.pending.is_empty() {
            self.pending.push('\n');
        }
        self.flush_if_long()
    }

    pub fn flush(&mut self) -> Result<()> {
        if let Place::Section { paragraph, .. } = &mut self.place {
            *paragraph = self.first;
        }
        self.out.part(&self.place, self.pending.trim_start())?;
        self.pending.clear();
        Ok(())
    }

    fn flush_if_long(&mut self) -> Result<()> {
        if self.pending.len() >= PIECE {
            self.flush()?;
        }
        Ok(())
    }
}

/// Reads one flow of text. `headings` is given for the main text only.
fn story(
    mut xml: Xml<'_>,
    out: &mut Out<'_>,
    headings: Option<&HashSet<String>>,
    place: Place,
) -> Result<()> {
    let mut story = Story::new(out, place);
    let mut open: Vec<Paragraph> = Vec::new();
    let mut number = 0;
    let mut in_text = false;
    let mut rows = 0_usize;
    loop {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                "p" => {
                    number += 1;
                    open.push(Paragraph {
                        number,
                        ..Paragraph::default()
                    });
                }
                "t" => in_text = true,
                "tab" | "ptab" | "br" | "cr" | "noBreakHyphen" => {
                    // Tab stops in the paragraph settings have the same name; `pPr` below skips them.
                    if let Some(paragraph) = open.last_mut() {
                        paragraph.text.push(match tag.name() {
                            "tab" | "ptab" => '\t',
                            "noBreakHyphen" => '-',
                            _ => '\n',
                        });
                    }
                }
                "pPr" => {
                    let heading = paragraph_is_heading(&mut xml, headings)?;
                    if let Some(paragraph) = open.last_mut() {
                        paragraph.heading = heading;
                    }
                }
                "tr" => rows += 1,
                // Text that is no longer in the document, field codes, formatting, and the second copy
                // that is kept for old programs.
                "del" | "moveFrom" | "delText" | "instrText" | "rPr" | "sectPr" | "tblPr"
                | "trPr" | "tcPr" | "Fallback" => xml.skip()?,
                _ => {}
            },
            Node::Text(text) if in_text => {
                if let Some(paragraph) = open.last_mut() {
                    paragraph.text.push_str(&text);
                    if paragraph.text.len() > 4 * PIECE_MAX {
                        let text = std::mem::take(&mut paragraph.text);
                        story.add(&text, paragraph.number);
                        story.flush()?;
                    }
                }
            }
            Node::Text(_) => {}
            Node::Close(name) => match name.as_str() {
                "t" => in_text = false,
                "p" => {
                    let Some(paragraph) = open.pop() else {
                        continue;
                    };
                    if rows == 0 {
                        story.paragraph(&paragraph.text, paragraph.number, paragraph.heading)?;
                    } else {
                        story.cell_paragraph(&paragraph.text, paragraph.number)?;
                    }
                }
                "tc" => story.end_cell(),
                "tr" => {
                    rows = rows.saturating_sub(1);
                    story.end_row()?;
                }
                _ => {}
            },
            Node::End => return story.flush(),
        }
    }
}

/// Reads the settings of a paragraph up to their end.
fn paragraph_is_heading(xml: &mut Xml<'_>, headings: Option<&HashSet<String>>) -> Result<bool> {
    let mut by_style = false;
    let mut by_level = None;
    let mut depth = 1;
    while depth > 0 {
        match xml.next()? {
            Node::Open(tag) => match tag.name() {
                // Settings from before a tracked change.
                "pPrChange" => xml.skip()?,
                name => {
                    depth += 1;
                    let value = tag.get("val");
                    match (name, value, headings) {
                        ("pStyle", Some(id), Some(headings)) => by_style = headings.contains(&id),
                        ("outlineLvl", Some(level), Some(_)) => {
                            by_level = Some(is_heading_level(&level));
                        }
                        _ => {}
                    }
                }
            },
            Node::Close(_) => depth -= 1,
            Node::Text(_) => {}
            Node::End => break,
        }
    }
    Ok(by_level.unwrap_or(by_style))
}
