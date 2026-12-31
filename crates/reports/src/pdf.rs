//! A PDF with plain text and one table: no links, scripts, forms or pictures. The two fonts inside the app
//! cover Latin, Greek, Cyrillic and Devanagari (Hindi). A letter that neither has is drawn as an empty box,
//! and `unprintable` counts them, so that the person hears about it.

use crate::{Block, Report, blocks, clean};
use harfrust::{Buffer, Direction, Script, ShapeOptions, ShapePlan, ShaperFont};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::{Page, PageSettings};
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use std::cell::RefCell;
use std::io;
use std::ops::Range;
use std::rc::Rc;
use unicode_linebreak::{BreakOpportunity, linebreaks};

const LATIN: &[u8] = include_bytes!("../fonts/NotoSans-Regular.ttf");
const DEVANAGARI: &[u8] = include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf");

// A4, in points.
const WIDTH: f32 = 595.0;
const HEIGHT: f32 = 842.0;
const SIDE: f32 = 50.0;
const TOP: f32 = 50.0;
const BOTTOM: f32 = HEIGHT - 60.0;
const TEXT: f32 = 10.0;
const SMALL: f32 = 8.5;
/// Devanagari has signs above and below the line, so lines are further apart than for Latin alone.
const LINE: f32 = 1.45;
const GAP: f32 = 8.0;
/// Shares of the page's width.
const COLUMNS: [f32; 4] = [0.36, 0.38, 0.12, 0.14];

struct Plan {
    font: usize,
    script: Option<Script>,
    shape: Rc<ShapePlan>,
}

struct Fonts {
    faces: [harfrust::Font; 2],
    fonts: [Font; 2],
    /// Working out how a script is shaped takes far longer than shaping a word with it.
    plans: RefCell<Vec<Plan>>,
}

impl Fonts {
    fn new() -> io::Result<Self> {
        let broken = || io::Error::other("a font of the app cannot be read");
        let face = |bytes: &'static [u8]| harfrust::Font::new(bytes, 0).ok_or_else(broken);
        let font = |bytes: &'static [u8]| Font::new(bytes.into(), 0).ok_or_else(broken);
        Ok(Self {
            faces: [face(LATIN)?, face(DEVANAGARI)?],
            fonts: [font(LATIN)?, font(DEVANAGARI)?],
            plans: RefCell::default(),
        })
    }

    fn plan(&self, font: usize, script: Option<Script>) -> Rc<ShapePlan> {
        let mut plans = self.plans.borrow_mut();
        let known = plans
            .iter()
            .find(|plan| plan.font == font && plan.script == script);
        if let Some(plan) = known {
            return Rc::clone(&plan.shape);
        }
        let shape = Rc::new(ShapePlan::new(
            &self.faces[font],
            Direction::LeftToRight,
            script,
            None,
            &[],
        ));
        plans.push(Plan {
            font,
            script,
            shape: Rc::clone(&shape),
        });
        shape
    }

    fn has(&self, font: usize, sign: char) -> bool {
        ShaperFont::new(&self.faces[font])
            .nominal_glyph(sign.into())
            .is_some()
    }

    /// Spaces and commas stay with the word before them. A sign that no font has does too.
    fn pick(&self, sign: char, before: Option<usize>) -> usize {
        let joins = matches!(sign, '\u{200c}' | '\u{200d}');
        match before {
            Some(font) if joins || self.has(font, sign) => font,
            _ if self.has(0, sign) => 0,
            _ if self.has(1, sign) => 1,
            _ => before.unwrap_or(0),
        }
    }
}

/// The next letters of one line in one font.
struct Run {
    font: usize,
    glyphs: Vec<KrillaGlyph>,
}

#[derive(Default)]
struct Line {
    runs: Vec<Run>,
    width: f32,
}

impl Line {
    fn add(&mut self, font: usize, glyph: KrillaGlyph, size: f32) {
        self.width += glyph.x_advance * size;
        match self.runs.last_mut() {
            Some(run) if run.font == font => run.glyphs.push(glyph),
            _ => self.runs.push(Run {
                font,
                glyphs: vec![glyph],
            }),
        }
    }
}

/// Text that was cut into lines. The glyphs point into `text`, so that a reader can copy and search it.
struct Laid {
    text: String,
    lines: Vec<Line>,
}

fn printable(text: &str) -> String {
    clean(text).replace('\t', " ").trim_end().to_owned()
}

fn shape(fonts: &Fonts, text: &str, part: Range<usize>, out: &mut Vec<(usize, KrillaGlyph)>) {
    let mut start = part.start;
    while start < part.end {
        let mut font = None;
        let mut end = part.end;
        for (at, sign) in text[start..part.end].char_indices() {
            let next = fonts.pick(sign, font);
            if font.is_some_and(|font| font != next) {
                end = start + at;
                break;
            }
            font = Some(next);
        }
        let font = font.unwrap_or(0);
        let face = &fonts.faces[font];
        let mut buffer = Buffer::new();
        buffer.push_str(&text[start..end]);
        buffer.guess_segment_properties();
        buffer.set_direction(Direction::LeftToRight);
        let plan = fonts.plan(font, buffer.script());
        let options = ShapeOptions::new().plan(Some(&plan));
        // It fails only without a direction or a fitting plan, and both are set here.
        let done = harfrust::shape(&ShaperFont::new(face), &mut buffer, options);
        debug_assert!(done.is_ok());
        let unit = f32::from(face.units_per_em());
        let infos = buffer.glyph_infos();
        for (index, (info, place)) in infos.iter().zip(buffer.glyph_positions()).enumerate() {
            let from = info.cluster as usize;
            let to = infos[index..]
                .iter()
                .map(|next| next.cluster as usize)
                .find(|&next| next != from)
                .unwrap_or(end - start);
            out.push((
                font,
                KrillaGlyph::new(
                    GlyphId::new(info.glyph_id),
                    place.x_advance as f32 / unit,
                    place.x_offset as f32 / unit,
                    place.y_offset as f32 / unit,
                    0.0,
                    start + from..start + to,
                    None,
                ),
            ));
        }
        start = end;
    }
}

fn lay(fonts: &Fonts, text: &str, size: f32, width: f32) -> Laid {
    let text = printable(text);
    let mut lines = vec![Line::default()];
    let mut start = 0;
    let mut glyphs = Vec::new();
    for (end, kind) in linebreaks(&text) {
        let word = text[start..end].trim_end();
        let words_end = start + word.len();
        glyphs.clear();
        // The end of a line is no letter.
        let spaces =
            text[words_end..end].trim_end_matches(['\n', '\u{2028}', '\u{2029}', '\u{85}']);
        shape(fonts, &text, start..words_end + spaces.len(), &mut glyphs);
        let word_width: f32 = glyphs
            .iter()
            .filter(|(_, glyph)| glyph.text_range.start < words_end)
            .map(|(_, glyph)| glyph.x_advance * size)
            .sum();
        let last = lines.len() - 1;
        if lines[last].width > 0.0 && lines[last].width + word_width > width {
            lines.push(Line::default());
        }
        // A long path or name has no place to break, so it breaks between two letters.
        let mut letter = usize::MAX;
        for (font, glyph) in glyphs.drain(..) {
            let last = lines.len() - 1;
            let new_letter = glyph.text_range.start != letter;
            letter = glyph.text_range.start;
            let line = &lines[last];
            if new_letter
                && letter < words_end
                && line.width > 0.0
                && line.width + glyph.x_advance * size > width
            {
                lines.push(Line::default());
            }
            let last = lines.len() - 1;
            lines[last].add(font, glyph, size);
        }
        if kind == BreakOpportunity::Mandatory && end < text.len() {
            lines.push(Line::default());
        }
        start = end;
    }
    Laid { text, lines }
}

fn grey(level: u8) -> rgb::Color {
    rgb::Color::new(level, level, level)
}

fn draw(surface: &mut Surface, fonts: &Fonts, laid: &Laid, line: usize, x: f32, y: f32, size: f32) {
    let Some(line) = laid.lines.get(line) else {
        return;
    };
    let mut x = x;
    for run in &line.runs {
        surface.draw_glyphs(
            Point::from_xy(x, y),
            &run.glyphs,
            fonts.fonts[run.font].clone(),
            &laid.text,
            size,
            false,
        );
        x += run
            .glyphs
            .iter()
            .map(|glyph| glyph.x_advance * size)
            .sum::<f32>();
    }
}

/// What stands on one page, kept until the page is full: krilla draws one page at a time.
struct Sheet<'a> {
    document: &'a mut Document,
    fonts: &'a Fonts,
    marks: Vec<Mark>,
    y: f32,
    number: usize,
}

enum Mark {
    Text {
        laid: Rc<Laid>,
        line: usize,
        x: f32,
        y: f32,
        size: f32,
    },
    Rule {
        y: f32,
    },
}

impl Sheet<'_> {
    fn finish(&mut self) -> io::Result<()> {
        let settings = PageSettings::from_wh(WIDTH, HEIGHT)
            .ok_or_else(|| io::Error::other("the page has no size"))?;
        self.number += 1;
        let number = lay(self.fonts, &format!("Page {}", self.number), SMALL, WIDTH);
        let mut page: Page = self.document.start_page_with(settings);
        let mut surface = page.surface();
        let ink = |level| {
            Some(Fill {
                paint: grey(level).into(),
                ..Default::default()
            })
        };
        surface.set_fill(ink(20));
        for mark in &self.marks {
            match mark {
                Mark::Text {
                    laid,
                    line,
                    x,
                    y,
                    size,
                } => {
                    draw(&mut surface, self.fonts, laid, *line, *x, *y, *size);
                }
                Mark::Rule { y } => {
                    let mut path = PathBuilder::new();
                    path.move_to(SIDE, *y);
                    path.line_to(WIDTH - SIDE, *y);
                    if let Some(path) = path.finish() {
                        surface.set_fill(None);
                        surface.set_stroke(Some(Stroke {
                            paint: grey(190).into(),
                            width: 0.5,
                            ..Default::default()
                        }));
                        surface.draw_path(&path);
                        surface.set_stroke(None);
                        surface.set_fill(ink(20));
                    }
                }
            }
        }
        surface.set_fill(ink(110));
        draw(
            &mut surface,
            self.fonts,
            &number,
            0,
            SIDE,
            HEIGHT - 32.0,
            SMALL,
        );
        surface.finish();
        page.finish();
        self.marks.clear();
        self.y = TOP;
        Ok(())
    }

    fn room(&mut self, height: f32) -> io::Result<()> {
        if self.y > TOP && self.y + height > BOTTOM {
            self.finish()?;
        }
        Ok(())
    }

    fn text(&mut self, text: &str, size: f32, indent: f32) -> io::Result<()> {
        let laid = Rc::new(lay(self.fonts, text, size, WIDTH - 2.0 * SIDE - indent));
        for line in 0..laid.lines.len() {
            self.room(size * LINE)?;
            self.put(&laid, line, SIDE + indent, size);
            self.y += size * LINE;
        }
        Ok(())
    }

    /// `y` is the top of the line; letters stand on a base line lower down.
    fn put(&mut self, laid: &Rc<Laid>, line: usize, x: f32, size: f32) {
        self.marks.push(Mark::Text {
            laid: Rc::clone(laid),
            line,
            x,
            y: self.y + size * 1.1,
            size,
        });
    }

    fn row(&mut self, cells: [&str; 4], head: Option<[&str; 4]>) -> io::Result<()> {
        let full = WIDTH - 2.0 * SIDE;
        let mut place = 0;
        let cells = cells.map(|cell| {
            let share = COLUMNS[place];
            place += 1;
            Rc::new(lay(self.fonts, cell, SMALL, full * share - GAP))
        });
        let lines = cells.iter().map(|laid| laid.lines.len()).max().unwrap_or(1);
        let step = SMALL * LINE;
        let height = step * lines as f32 + 5.0;
        // A row stays on one page when a page can hold it. A longer one goes on with the next page.
        let wanted = if height < (BOTTOM - TOP) / 2.0 {
            height
        } else {
            step
        };
        for line in 0..lines {
            let need = if line == 0 { wanted } else { step };
            if self.y > TOP && self.y + need > BOTTOM {
                self.finish()?;
                if let Some(head) = head {
                    self.row(head, None)?;
                }
            }
            let mut x = SIDE;
            for (cell, share) in cells.iter().zip(COLUMNS) {
                self.put(cell, line, x, SMALL);
                x += full * share;
            }
            self.y += step;
        }
        self.y += 2.0;
        self.marks.push(Mark::Rule { y: self.y });
        self.y += 3.0;
        Ok(())
    }
}

pub(crate) fn write(report: &Report) -> io::Result<Vec<u8>> {
    let fonts = Fonts::new()?;
    let mut document = Document::new();
    document.set_metadata(
        Metadata::new()
            .title(printable(&report.title))
            .creator("Nearfold".into()),
    );
    let mut sheet = Sheet {
        document: &mut document,
        fonts: &fonts,
        marks: Vec::new(),
        y: TOP,
        number: 0,
    };
    for block in blocks(report) {
        match block {
            Block::Title(text) => {
                sheet.text(&text, 18.0, 0.0)?;
                sheet.y += 6.0;
            }
            Block::Heading(text) => {
                sheet.y += 10.0;
                // Not alone at the foot of a page.
                sheet.room(60.0)?;
                sheet.text(text, 13.0, 0.0)?;
                sheet.y += 4.0;
            }
            Block::Text(text) => {
                sheet.text(&text, TEXT, 0.0)?;
                sheet.y += 4.0;
            }
            Block::Bullet(text) => {
                sheet.room(TEXT * LINE)?;
                sheet.put(&Rc::new(lay(&fonts, "•", TEXT, WIDTH)), 0, SIDE, TEXT);
                sheet.text(&text, TEXT, 12.0)?;
                sheet.y += 3.0;
            }
            Block::Table(head, rows) => {
                sheet.row(head, None)?;
                for row in &rows {
                    sheet.row(row.each_ref().map(String::as_str), Some(head))?;
                }
            }
        }
    }
    if !sheet.marks.is_empty() || sheet.number == 0 {
        sheet.finish()?;
    }
    document
        .finish()
        .map_err(|error| io::Error::other(format!("{error:?}")))
}

pub(crate) fn unprintable(report: &Report) -> usize {
    let Ok(fonts) = Fonts::new() else {
        return 0;
    };
    let count = |text: &str| {
        printable(text)
            .chars()
            .filter(|&sign| {
                // Signs without a shape of their own, such as the one that asks for a coloured emoji.
                let unseen = matches!(sign, '\n' | '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}' | '\u{2029}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}');
                !unseen && !fonts.has(0, sign) && !fonts.has(1, sign)
            })
            .count()
    };
    blocks(report)
        .iter()
        .map(|block| match block {
            Block::Title(text) | Block::Text(text) | Block::Bullet(text) => count(text),
            Block::Heading(_) => 0,
            Block::Table(_, rows) => rows.iter().flatten().map(|cell| count(cell)).sum(),
        })
        .sum()
}
