//! Opens a photo or another picture file, and makes it ready for OCR.

use crate::Failure;
use crate::image::{Drawn, Picture, prepare};
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

/// Larger than the largest phone cameras make.
const MAX_PIXELS: u64 = 220_000_000;
const MAX_SIDE: u32 = 30_000;
/// A page fills most of a picture that somebody took to keep its text, and is easy to read at this size.
const ENOUGH_PIXELS: f32 = 12_000_000.0;
/// Text on a screen is about half as high as Tesseract likes it. Pictures with shorter sides than this are
/// drawn twice as large.
const SMALL: u32 = 2_000;
/// Icons and buttons.
const TOO_SMALL: u32 = 64;
const DARK: u8 = 110;

/// Whether the file starts like a picture that [`open`] can read.
pub fn is_known(bytes: &[u8]) -> bool {
    format(bytes).is_some()
}

fn format(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes)
        .ok()
        .filter(|format| matches!(format, ImageFormat::Jpeg | ImageFormat::Png))
}

/// The size is looked at before anything is unpacked, because a small file can claim a huge picture.
pub fn open(bytes: &[u8], memory: usize) -> Result<Drawn, Failure> {
    let format = format(bytes).ok_or(Failure::NotAPdf)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    // Room for the grey copies and everything else.
    limits.max_alloc = Some(memory as u64 / 2);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(failure)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Failure::TooLarge);
    }
    if width.min(height) < TOO_SMALL {
        return Ok(Drawn::Blank);
    }
    // Phones save a picture as the sensor saw it, and note how it was held.
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let grey = grey(DynamicImage::from_decoder(decoder).map_err(failure)?);
    let mut picture = DynamicImage::ImageLuma8(resize(grey));
    picture.apply_orientation(orientation);
    let grey = picture.into_luma8();
    let drawn = drawn_on(grey.as_raw());
    let mut picture = Picture {
        width: grey.width() as usize,
        height: grey.height() as usize,
        // Nobody knows how large the paper was. Tesseract only needs a likely size for the letters.
        dpi: 300,
        grey: grey.into_raw(),
    };
    // A screen has no specks and no uneven light, so cleaning it up could only do harm.
    if let Some(ground) = drawn {
        if ground < DARK {
            // Tesseract reads light letters on dark less well.
            for shade in &mut picture.grey {
                *shade = 255 - *shade;
            }
        }
        return Ok(Drawn::Picture(picture));
    }
    Ok(if prepare(&mut picture) {
        Drawn::Picture(picture)
    } else {
        Drawn::Blank
    })
}

/// The shade of the background, when the picture was drawn by a program, such as a screenshot: a large part
/// of it then has exactly one shade, which no camera delivers.
fn drawn_on(grey: &[u8]) -> Option<u8> {
    let mut counts = [0_usize; 256];
    for &shade in grey {
        counts[usize::from(shade)] += 1;
    }
    let (ground, count) = (0_u8..=255).zip(counts).max_by_key(|&(_, count)| count)?;
    // One shade everywhere is a blank picture, which is told apart later.
    (count * 3 > grey.len() && count < grey.len()).then_some(ground)
}

fn failure(error: ImageError) -> Failure {
    match error {
        ImageError::Limits(_) => Failure::TooLarge,
        _ => Failure::NotAPdf,
    }
}

/// What is see-through becomes white, as on paper. Otherwise black letters on nothing would be black on black.
fn grey(picture: DynamicImage) -> GrayImage {
    if !picture.color().has_alpha() {
        return picture.into_luma8();
    }
    let picture = picture.into_luma_alpha8();
    let (width, height) = picture.dimensions();
    let blended = picture
        .pixels()
        .map(|pixel| {
            let (shade, solid) = (u32::from(pixel.0[0]), u32::from(pixel.0[1]));
            ((shade * solid + 255 * (255 - solid)) / 255) as u8
        })
        .collect();
    GrayImage::from_raw(width, height, blended).expect("one byte for each pixel")
}

fn resize(picture: GrayImage) -> GrayImage {
    let (width, height) = picture.dimensions();
    let pixels = width as f32 * height as f32;
    if width.max(height) < SMALL {
        return imageops::resize(&picture, width * 2, height * 2, FilterType::Triangle);
    }
    if pixels <= ENOUGH_PIXELS {
        return picture;
    }
    let scale = (ENOUGH_PIXELS / pixels).sqrt();
    let side = |length: u32| ((length as f32 * scale) as u32).max(1);
    // The average of the pixels that fall together, which needs no further memory.
    imageops::thumbnail(&picture, side(width), side(height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayAlphaImage, LumaA};

    #[test]
    fn what_is_see_through_becomes_white() {
        let mut picture = GrayAlphaImage::new(2, 1);
        picture.put_pixel(1, 0, LumaA([0, 255]));
        let grey = grey(DynamicImage::ImageLumaA8(picture));
        assert_eq!(grey.into_raw(), [255, 0]);
    }

    #[test]
    fn broken_and_boastful_pictures_are_refused() {
        let screen = include_bytes!("../tests/fixtures/screen.png");
        let open = |bytes: &[u8]| open(bytes, 1 << 30);
        assert!(matches!(open(screen), Ok(Drawn::Picture(_))));
        assert!(matches!(open(&screen[..200]), Err(Failure::NotAPdf)));
        // Cut off or changed anywhere, a photo is read or refused, and never stops the program.
        let mut photo = Cursor::new(Vec::new());
        GrayImage::from_fn(120, 90, |x, y| image::Luma([(x * y % 251) as u8]))
            .write_to(&mut photo, ImageFormat::Jpeg)
            .unwrap();
        let photo = photo.into_inner();
        for at in (0..photo.len()).step_by(29) {
            let _ = open(&photo[..at]);
            let mut changed = photo.clone();
            changed[at] ^= 0xff;
            let _ = open(&changed);
        }
        // A width of 4 billion pixels, in a file of 4 KB.
        let mut wide = screen.to_vec();
        wide[16..20].fill(0xff);
        assert!(open(&wide).is_err());
    }

    #[test]
    fn large_pictures_shrink_and_small_ones_grow() {
        let size = |width, height| resize(GrayImage::new(width, height)).dimensions();
        assert_eq!(size(1_000, 700), (2_000, 1_400));
        assert_eq!(size(4_000, 3_000), (4_000, 3_000));
        assert_eq!(size(8_000, 6_000), (4_000, 3_000));
    }
}
