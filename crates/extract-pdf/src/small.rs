//! Small pictures of photos and of the first page of a PDF, in colour, for a list of files. Each is drawn anew and
//! written as a plain JPEG, so nothing of the original file reaches the app.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use std::io::Cursor;

/// As for reading photos.
const MAX_PIXELS: u64 = 220_000_000;
const MAX_SIDE: u32 = 30_000;
const SIDES: std::ops::RangeInclusive<u32> = 32..=1024;
const QUALITY: u8 = 82;

pub fn of_photo(bytes: &[u8], side: u32, memory: usize) -> Option<Vec<u8>> {
    let format = image::guess_format(bytes)
        .ok()
        .filter(|format| matches!(format, ImageFormat::Jpeg | ImageFormat::Png))?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(memory as u64 / 2);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    // The size is looked at before anything is unpacked.
    if u64::from(width) * u64::from(height) > MAX_PIXELS || width.min(height) == 0 {
        return None;
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let picture = DynamicImage::from_decoder(decoder).ok()?;
    let side = clamp(side).min(width.max(height));
    let mut picture = picture.thumbnail(side, side);
    picture.apply_orientation(orientation);
    jpeg(&on_white(&picture))
}

pub fn of_page(pdf: &Pdf, side: u32) -> Option<Vec<u8>> {
    let page = pdf.pages().first()?;
    let (width, height) = page.render_dimensions();
    if !(width.is_finite() && height.is_finite() && width >= 1.0 && height >= 1.0) {
        return None;
    }
    let scale = clamp(side) as f32 / width.max(height);
    // Less than a pixel wide cannot be drawn.
    if width.min(height) * scale < 1.0 {
        return None;
    }
    let pixmap = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let colours = pixmap
        .data()
        .iter()
        .flat_map(|pixel| [pixel.r, pixel.g, pixel.b])
        .collect();
    jpeg(&RgbImage::from_raw(
        u32::from(pixmap.width()),
        u32::from(pixmap.height()),
        colours,
    )?)
}

fn clamp(side: u32) -> u32 {
    side.clamp(*SIDES.start(), *SIDES.end())
}

/// JPEG knows nothing see-through.
fn on_white(picture: &DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.to_rgb8();
    }
    let from = picture.to_rgba8();
    RgbImage::from_fn(from.width(), from.height(), |x, y| {
        let [red, green, blue, solid] = from.get_pixel(x, y).0;
        let solid = u32::from(solid);
        Rgb([red, green, blue]
            .map(|shade| ((u32::from(shade) * solid + 255 * (255 - solid)) / 255) as u8))
    })
}

fn jpeg(picture: &RgbImage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, QUALITY)
        .encode_image(picture)
        .ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma, Rgba, RgbaImage};

    fn png(picture: &DynamicImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_photo_is_made_small_and_never_large() {
        let size = |bytes: &[u8]| {
            let small = image::load_from_memory(&of_photo(bytes, 200, 1 << 30).unwrap()).unwrap();
            (small.width(), small.height())
        };
        let grey = |width, height| {
            png(&DynamicImage::ImageLuma8(GrayImage::from_fn(
                width,
                height,
                |x, y| Luma([(x ^ y) as u8]),
            )))
        };
        assert_eq!(size(&grey(800, 400)), (200, 100));
        assert_eq!(size(&grey(40, 30)), (40, 30));
    }

    #[test]
    fn what_is_see_through_becomes_white_and_colours_stay() {
        let mut picture = RgbaImage::from_pixel(64, 64, Rgba([200, 20, 20, 255]));
        for y in 0..64 {
            for x in 0..32 {
                picture.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        let small = of_photo(&png(&DynamicImage::ImageRgba8(picture)), 64, 1 << 30).unwrap();
        let small = image::load_from_memory(&small).unwrap().to_rgb8();
        assert!(small.get_pixel(5, 30).0.iter().all(|shade| *shade > 240));
        let [red, green, _] = small.get_pixel(58, 30).0;
        assert!(red > 170 && green < 60);
    }

    #[test]
    fn the_first_page_of_a_pdf_is_drawn_and_damaged_files_give_nothing() {
        let bytes = include_bytes!("../tests/fixtures/tables.pdf").to_vec();
        let small = of_page(&Pdf::new(bytes).unwrap(), 200).unwrap();
        let small = image::load_from_memory(&small).unwrap();
        assert_eq!(small.width().max(small.height()), 200);
        assert!(of_photo(b"not a picture", 200, 1 << 30).is_none());
        let screen = include_bytes!("../tests/fixtures/screen.png");
        assert!(of_photo(&screen[..200], 200, 1 << 30).is_none());
    }
}
