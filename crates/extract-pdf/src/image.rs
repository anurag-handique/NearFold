//! Draws a page as a grey picture that is ready for OCR.

use hayro::hayro_interpret::{InterpreterSettings, InterpreterWarning};
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tesseract is trained for text at about this resolution.
const DPI: f32 = 300.0;
/// An A3 page at 300 dpi has 17 million pixels. Larger pages are drawn at a lower resolution.
const MAX_PIXELS: f32 = 18_000_000.0;
const MAX_SIDE: f32 = 12_000.0;
/// A page whose darkest and lightest parts differ less than this is blank.
const MIN_CONTRAST: u8 = 24;
/// A page with a larger share of specks than this is smoothed.
const MAX_SPECKS: f32 = 0.004;

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
    /// One byte for each pixel, row by row; 0 is black.
    pub grey: Vec<u8>,
}

impl Picture {
    /// The same picture, turned a quarter to the right.
    pub fn turned(&self) -> Self {
        let mut grey = Vec::with_capacity(self.grey.len());
        for x in 0..self.width {
            grey.extend(
                (0..self.height)
                    .rev()
                    .map(|y| self.grey[y * self.width + x]),
            );
        }
        Self {
            width: self.height,
            height: self.width,
            dpi: self.dpi,
            grey,
        }
    }
}

pub enum Drawn {
    Blank,
    Picture(Picture),
}

/// Draws the page at `index`. The second value is false when a picture on it could not be decoded, so
/// that part of the page is missing.
pub fn draw(pdf: &Pdf, index: usize) -> Option<(Drawn, bool)> {
    let page = pdf.pages().get(index)?;
    let (width, height) = page.render_dimensions();
    let scale = scale(width, height)?;
    let complete = Arc::new(AtomicBool::new(true));
    let seen = Arc::clone(&complete);
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |warning| {
            if matches!(warning, InterpreterWarning::ImageDecodeFailure) {
                seen.store(false, Ordering::Relaxed);
            }
        }),
        ..InterpreterSettings::default()
    };
    let pixmap = render(
        page,
        &RenderCache::new(),
        &settings,
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let grey: Vec<u8> = pixmap
        .data()
        .iter()
        .map(|pixel| {
            let sum =
                u32::from(pixel.r) * 299 + u32::from(pixel.g) * 587 + u32::from(pixel.b) * 114;
            (sum / 1000) as u8
        })
        .collect();
    let mut picture = Picture {
        width: usize::from(pixmap.width()),
        height: usize::from(pixmap.height()),
        dpi: (scale * 72.0) as u32,
        grey,
    };
    if picture.grey.is_empty() {
        return None;
    }
    let drawn = if prepare(&mut picture) {
        Drawn::Picture(picture)
    } else {
        Drawn::Blank
    };
    Some((drawn, complete.load(Ordering::Relaxed)))
}

fn scale(width: f32, height: f32) -> Option<f32> {
    if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
        return None;
    }
    let scale = (DPI / 72.0)
        .min((MAX_PIXELS / (width * height)).sqrt())
        .min(MAX_SIDE / width.max(height));
    (width.min(height) * scale >= 1.0).then_some(scale)
}

/// Cleans up what Tesseract copes with badly: specks and uneven light. Each step is left out when the
/// page does not need it, so that a good scan is not made worse. Table lines stay: without them
/// Tesseract reads a table column by column. Returns false when the page is blank.
pub fn prepare(picture: &mut Picture) -> bool {
    let lightest = picture.grey.iter().copied().max().unwrap_or(0);
    let darkest = picture.grey.iter().copied().min().unwrap_or(0);
    if lightest - darkest < MIN_CONTRAST {
        return false;
    }
    // Twice, because a speck in a low-resolution scan covers several pixels of this picture.
    for _ in 0..2 {
        if specks(picture) > MAX_SPECKS {
            picture.grey = median(picture);
        }
    }
    even_out_light(picture);
    true
}

/// The middle value of a pixel and its eight neighbours. The edge of the picture is left as it is.
fn middle(grey: &[u8], width: usize, at: usize) -> u8 {
    let mut near = [0; 9];
    for (row, near) in near.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let start = at + row * width - width - 1;
        near.copy_from_slice(&grey[start..start + 3]);
    }
    *near.select_nth_unstable(4).1
}

/// The share of pixels that stand out from all around them, from a sample.
fn specks(picture: &Picture) -> f32 {
    let (mut seen, mut found) = (0_u32, 0_u32);
    for y in (1..picture.height.saturating_sub(1)).step_by(5) {
        for x in (1..picture.width.saturating_sub(1)).step_by(5) {
            let at = y * picture.width + x;
            seen += 1;
            if picture.grey[at].abs_diff(middle(&picture.grey, picture.width, at)) > 60 {
                found += 1;
            }
        }
    }
    found as f32 / seen.max(1) as f32
}

fn median(picture: &Picture) -> Vec<u8> {
    let mut result = picture.grey.clone();
    for y in 1..picture.height.saturating_sub(1) {
        for x in 1..picture.width.saturating_sub(1) {
            let at = y * picture.width + x;
            result[at] = middle(&picture.grey, picture.width, at);
        }
    }
    result
}

/// Makes the paper equally light everywhere. The paper's shade is taken from square tiles, as the
/// value that a fifth of the tile is lighter than, and blended between them.
fn even_out_light(picture: &mut Picture) {
    const TILE: usize = 64;
    let (columns, rows) = (picture.width.div_ceil(TILE), picture.height.div_ceil(TILE));
    let mut paper = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let mut counts = [0_usize; 256];
            let mut pixels = 0;
            for y in (row * TILE..((row + 1) * TILE).min(picture.height)).step_by(2) {
                let line = &picture.grey[y * picture.width..][..picture.width];
                for x in (column * TILE..((column + 1) * TILE).min(picture.width)).step_by(2) {
                    counts[usize::from(line[x])] += 1;
                    pixels += 1;
                }
            }
            let mut lighter = 0;
            let shade = (0..256)
                .rev()
                .find(|&shade| {
                    lighter += counts[shade];
                    lighter * 5 > pixels
                })
                .unwrap_or(255);
            paper.push(shade as f32);
        }
    }
    // A tile inside a dark picture or a thick line has no paper of its own to judge by.
    let mut sorted = paper.clone();
    sorted.sort_by(f32::total_cmp);
    let (dark, light) = (sorted[sorted.len() / 20], sorted[sorted.len() * 19 / 20]);
    if dark > light * 0.85 {
        return;
    }
    let shade = |column: usize, row: usize| paper[row * columns + column].max(light * 0.15);
    for y in 0..picture.height {
        let (above, below, down) = between(y, TILE, rows);
        for x in 0..picture.width {
            let (left, right, across) = between(x, TILE, columns);
            let top = shade(left, above) * (1.0 - across) + shade(right, above) * across;
            let bottom = shade(left, below) * (1.0 - across) + shade(right, below) * across;
            let pixel = &mut picture.grey[y * picture.width + x];
            let paper = top * (1.0 - down) + bottom * down;
            *pixel = (f32::from(*pixel) / paper * 255.0).min(255.0) as u8;
        }
    }
}

/// The two tiles whose centres are on either side of `at`, and how far it is towards the second.
fn between(at: usize, tile: usize, tiles: usize) -> (usize, usize, f32) {
    let position = ((at as f32 + 0.5) / tile as f32 - 0.5).clamp(0.0, (tiles - 1) as f32);
    let first = position as usize;
    (first, (first + 1).min(tiles - 1), position - first as f32)
}
