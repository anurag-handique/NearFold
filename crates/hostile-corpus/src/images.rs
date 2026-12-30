use crate::Category::{Control, Damaged, DecompressionLimit, Misleading, Reference};
use crate::Expected::{Read, ReadOrRefuse};
use crate::{Format, HostileFile};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use std::io::Write;

const PIECES: &str = "A clean error, or the part of the picture that is there.";

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(data);
    out.extend(crc.sum().to_be_bytes());
    out
}

/// A white picture in shades of grey, one byte for each dot. `rows` may differ from `height`.
fn png(width: u32, height: u32, rows: u32) -> Vec<u8> {
    let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    header.extend([8, 0, 0, 0, 0]);
    let mut line = vec![0xff; width.min(8_192) as usize + 1];
    line[0] = 0; // no filter
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    for _ in 0..rows {
        encoder.write_all(&line).expect("memory never fails");
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(
        b"IDAT",
        &encoder.finish().expect("memory never fails"),
    ));
    out.extend(chunk(b"IEND", b""));
    out
}

/// An even grey picture. `size` is what the header claims; the data covers 8 by 8 dots.
fn jpeg(size: u16) -> Vec<u8> {
    let mut out = b"\xff\xd8\xff\xdb\x00\x43\x00".to_vec();
    out.extend([1; 64]);
    out.extend(b"\xff\xc0\x00\x0b\x08");
    out.extend(size.to_be_bytes());
    out.extend(size.to_be_bytes());
    out.extend([1, 1, 0x11, 0]);
    // Two code tables with one code each: "no change" and "end of block".
    for table in [0x00, 0x10] {
        out.extend([0xff, 0xc4, 0, 20, table, 1]);
        out.extend([0; 16]);
    }
    out.extend(b"\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00\x3f\xff\xd9");
    out
}

fn bmp(width: i32, height: i32) -> Vec<u8> {
    let mut out = b"BM".to_vec();
    for number in [70, 0, 54, 40, width, height] {
        out.extend(number.to_le_bytes());
    }
    out.extend([1, 0, 24, 0]);
    out.extend([0; 24]);
    out.extend([0xff; 16]);
    out
}

fn gif(size: u16) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    let size = [size.to_le_bytes(), size.to_le_bytes()].concat();
    out.extend(&size);
    out.extend([0x80, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff]);
    out.extend([0x2c, 0, 0, 0, 0]);
    out.extend(&size);
    out.extend([0, 2, 2, 0x44, 0x01, 0, 0x3b]);
    out
}

/// One dot. Its only directory names `next` as the one after it.
fn tiff(next: u32) -> Vec<u8> {
    // Width, height, bits, no compression, black is zero, data position, dots, rows, bytes.
    let tags: [(u16, u32); 9] = [
        (256, 1),
        (257, 1),
        (258, 8),
        (259, 1),
        (262, 1),
        (273, 122),
        (277, 1),
        (278, 1),
        (279, 1),
    ];
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    out.extend((tags.len() as u16).to_le_bytes());
    for (tag, value) in tags {
        out.extend(tag.to_le_bytes());
        out.extend(4u16.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend(value.to_le_bytes());
    }
    out.extend(next.to_le_bytes());
    out.push(0xff);
    out
}

pub fn add(files: &mut Vec<HostileFile>) {
    let ordinary_png = png(32, 32, 32);
    let ordinary_jpeg = jpeg(8);
    let mut changed = ordinary_png.clone();
    changed[17] ^= 1; // the width, which has a checksum
    let mut lying = b"RIFF\xff\xff\xff\xffWEBPVP8L\xff\xff\xff\xff\x2f".to_vec();
    lying.extend([0xff; 16]);
    let mut add = |path, category, bytes, description: &str, expected, safe: &str| {
        files.push(HostileFile::new(
            path,
            category,
            Format::Image,
            bytes,
            description,
            expected,
            safe,
        ));
    };
    let blank = "The picture opens. It is blank, so there is no text to find.";
    let huge = "The size is checked before any memory is reserved. A clean error.";

    add(
        "image/ordinary.png",
        Control,
        ordinary_png.clone(),
        "An ordinary white picture, 32 by 32.",
        Read,
        blank,
    );
    add(
        "image/ordinary.jpg",
        Control,
        ordinary_jpeg.clone(),
        "An ordinary grey picture, 8 by 8.",
        Read,
        blank,
    );
    add(
        "image/ordinary.gif",
        Control,
        gif(1),
        "An ordinary picture of one dot.",
        Read,
        blank,
    );
    add(
        "image/ordinary.bmp",
        Control,
        bmp(2, 2),
        "An ordinary white picture, 2 by 2.",
        Read,
        blank,
    );
    add(
        "image/ordinary.tif",
        Control,
        tiff(0),
        "An ordinary picture of one dot.",
        Read,
        blank,
    );
    add(
        "image/cut-in-half.png",
        Damaged,
        ordinary_png[..ordinary_png.len() / 2].to_vec(),
        "The first half of an ordinary picture.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "image/cut-short.jpg",
        Damaged,
        ordinary_jpeg[..ordinary_jpeg.len() - 14].to_vec(),
        "Stops before the picture data.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "image/wrong-checksum.png",
        Damaged,
        changed,
        "One bit of the header has changed, so its checksum is wrong.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "image/missing-rows.png",
        Damaged,
        png(32, 32, 4),
        "Holds 4 of its 32 rows.",
        ReadOrRefuse,
        PIECES,
    );
    add(
        "image/wrong-lengths.webp",
        Damaged,
        lying,
        "Every length in the header claims 4 GB, and the data is meaningless.",
        ReadOrRefuse,
        "A clean error.",
    );
    add(
        "image/circle.tif",
        Reference,
        tiff(8),
        "The list of pictures goes on in itself, for ever.",
        ReadOrRefuse,
        "The circle is noticed, or a limit for pages stops it.",
    );
    add(
        "image/claims-huge.png",
        Misleading,
        png(1_000_000_000, 1_000_000_000, 1),
        "Claims a billion dots each way and holds 8 KB of data.",
        ReadOrRefuse,
        huge,
    );
    add(
        "image/claims-huge.jpg",
        Misleading,
        jpeg(65_500),
        "Claims 65,500 dots each way, 4 GB as grey, and holds one block of 8 by 8.",
        ReadOrRefuse,
        huge,
    );
    add(
        "image/claims-huge.gif",
        Misleading,
        gif(65_535),
        "Claims 65,535 dots each way and holds one.",
        ReadOrRefuse,
        huge,
    );
    add(
        "image/claims-huge.bmp",
        Misleading,
        bmp(i32::MAX, i32::MIN),
        "Claims the largest possible width and the lowest possible height, which cannot be made \
         positive.",
        ReadOrRefuse,
        huge,
    );
    add(
        "image/large-when-unpacked.png",
        DecompressionLimit,
        png(5_000, 5_000, 5_000),
        "A white picture, 5,000 by 5,000, that unpacks to 25 MB.",
        ReadOrRefuse,
        "Opened if the limit allows it, or a clean error.",
    );
    files.last_mut().expect("just added").unpacked_bytes = Some(5_000 * 5_001);
}
