use std::io::Cursor;

use image_webp::WebPDecoder;
use png::{ColorType, Decoder, Limits, Transformations};
use webp_rust::{ImageBuffer, LosslessEncodingConfig, encode_lossless_with_config};

use super::image_size::{ImageSize, image_size, png_chunks, stays_upright};

const LONGEST_SIDE: u32 = 16_383;
const MOST_PIXELS: usize = 50_000_000;
const MANY_PIXELS: usize = 8_000_000;

const UNREADABLE: &str = "rasp cannot read every part of the file";
const NOT_SMALLER: &str =
    "a WebP with the same pixels is not smaller; show it smaller, or save it with fewer colours";
const DIFFERENT: &str = "the WebP that rasp made of it does not have the same pixels";

fn what_is_lost(bytes: &[u8]) -> Option<&'static str> {
    const PROFILE: &str = "it has a colour profile, which the copy would lose";
    let chunks = png_chunks(bytes)?;
    let has = |kind: &[u8; 4]| chunks.iter().any(|chunk| chunk.kind == *kind);
    chunks.iter().find_map(|chunk| match &chunk.kind {
        b"IHDR" if chunk.data.get(8) == Some(&16) => {
            Some("it has 16 bits for each colour, and WebP has 8")
        }
        b"acTL" | b"fcTL" | b"fdAT" => Some("it is animated"),
        b"iCCP" | b"cICP" | b"mDCV" | b"cLLI" => Some(PROFILE),
        b"gAMA" | b"cHRM" if !has(b"sRGB") => Some(PROFILE),
        b"eXIf" if !stays_upright(chunk.data) => {
            Some("its data says how to turn it, which the copy would lose")
        }
        b"sBIT" if chunk.data.iter().any(|bits| *bits != 8) => Some(PROFILE),
        b"tEXt" | b"zTXt" | b"iTXt"
            if [&b"Author\0"[..], b"Copyright\0", b"Disclaimer\0"]
                .iter()
                .any(|name| chunk.data.starts_with(name)) =>
        {
            Some("its data names its author, which the copy would lose")
        }
        b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"bKGD" | b"pHYs" | b"hIST" | b"tIME"
        | b"sRGB" | b"gAMA" | b"cHRM" | b"eXIf" | b"sBIT" | b"tEXt" | b"zTXt" | b"iTXt" => None,
        _ => Some("it holds data that rasp does not know"),
    })
}

fn pixels_of_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let limits = Limits {
        bytes: MOST_PIXELS * 8,
    };
    let mut decoder = Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_transformations(Transformations::EXPAND | Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(frame.buffer_size());
    match frame.color_type {
        ColorType::Rgba => Some(pixels),
        ColorType::GrayscaleAlpha => {
            let (pairs, _) = pixels.as_chunks::<2>();
            Some(
                pairs
                    .iter()
                    .flat_map(|[gray, alpha]| [*gray, *gray, *gray, *alpha])
                    .collect(),
            )
        }
        _ => None,
    }
}

fn pixels_of_webp(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).ok()?;
    let mut pixels = vec![0; decoder.output_buffer_size()?];
    decoder.read_image(&mut pixels).ok()?;
    if decoder.has_alpha() {
        return Some(pixels);
    }
    let (triples, _) = pixels.as_chunks::<3>();
    Some(
        triples
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
            .collect(),
    )
}

fn look_the_same(one: &[u8], other: &[u8]) -> bool {
    let ((one, _), (other, _)) = (one.as_chunks::<4>(), other.as_chunks::<4>());
    one.len() == other.len()
        && one
            .iter()
            .zip(other)
            .all(|(one, other)| one == other || (one[3] == 0 && other[3] == 0))
}

fn is_drawn_the_same(pixels: &[u8]) -> bool {
    let (pixels, _) = pixels.as_chunks::<4>();
    pixels.iter().all(|[red, green, blue, alpha]| {
        [red, green, blue]
            .iter()
            .all(|color| (u32::from(**color) * u32::from(*alpha)) % 255 * 2 < 255)
    })
}

#[derive(Debug)]
pub(crate) struct Made {
    pub(crate) bytes: Vec<u8>,
    pub(crate) is_drawn_the_same: bool,
}

pub(crate) fn as_webp(bytes: &[u8]) -> Result<Made, &'static str> {
    let ImageSize { width, height } = image_size(bytes).ok_or(UNREADABLE)?;
    if let Some(lost) = what_is_lost(bytes) {
        return Err(lost);
    }
    let sides = [width, height].map(|side| usize::try_from(side).unwrap_or(usize::MAX));
    let count = sides[0].saturating_mul(sides[1]);
    if width.max(height) > LONGEST_SIDE || count > MOST_PIXELS {
        return Err("it is too large for a WebP");
    }
    let pixels = pixels_of_png(bytes).ok_or(UNREADABLE)?;
    let image = ImageBuffer {
        width: sides[0],
        height: sides[1],
        rgba: pixels,
    };
    let effort = LosslessEncodingConfig {
        z_level: if count > MANY_PIXELS { 3 } else { 5 },
    };
    let made = encode_lossless_with_config(&image, &effort, None).map_err(|_| DIFFERENT)?;
    if made.len().saturating_mul(20) > bytes.len().saturating_mul(19) {
        return Err(NOT_SMALLER);
    }
    let same = image_size(&made) == Some(ImageSize { width, height })
        && pixels_of_webp(&made).is_some_and(|now| look_the_same(&image.rgba, &now));
    if same {
        Ok(Made {
            bytes: made,
            is_drawn_the_same: is_drawn_the_same(&image.rgba),
        })
    } else {
        Err(DIFFERENT)
    }
}

#[cfg(test)]
mod tests {
    use super::{as_webp, is_drawn_the_same, look_the_same, pixels_of_png, pixels_of_webp};
    use png::{BitDepth, ColorType, Encoder};

    fn png(color: ColorType, depth: BitDepth, extra: &[([u8; 4], &[u8])]) -> Vec<u8> {
        const SIDE: u32 = 96;
        let mut file = Vec::new();
        let mut encoder = Encoder::new(&mut file, SIDE, SIDE);
        encoder.set_color(color);
        encoder.set_depth(depth);
        encoder.set_compression(png::Compression::NoCompression);
        if color == ColorType::Indexed {
            encoder.set_palette(vec![200, 30, 40, 10, 20, 30, 0, 0, 0, 90, 90, 9]);
            encoder.set_trns(vec![255, 128, 0]);
        }
        let rows = usize::try_from(SIDE).unwrap();
        let samples = match color {
            ColorType::Grayscale | ColorType::Indexed => 1,
            ColorType::GrayscaleAlpha => 2,
            ColorType::Rgb => 3,
            ColorType::Rgba => 4,
        };
        let line = rows * samples * if depth == BitDepth::Sixteen { 2 } else { 1 };
        let data: Vec<u8> = (0..rows * line)
            .map(|at| {
                let value = u8::try_from(at.div_euclid(7) % 251).unwrap();
                if color == ColorType::Indexed {
                    value % 4
                } else {
                    value
                }
            })
            .collect();
        let mut writer = encoder.write_header().unwrap();
        for (kind, data) in extra {
            writer
                .write_chunk(png::chunk::ChunkType(*kind), data)
                .unwrap();
        }
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        file
    }

    #[test]
    fn every_kind_of_png_keeps_its_pixels() {
        for color in [
            ColorType::Grayscale,
            ColorType::GrayscaleAlpha,
            ColorType::Indexed,
            ColorType::Rgb,
            ColorType::Rgba,
        ] {
            let before = png(color, BitDepth::Eight, &[(*b"sRGB", &[0])]);
            let after = as_webp(&before).unwrap().bytes;
            assert!(after.len() < before.len(), "{color:?}");
            let (one, other) = (
                pixels_of_png(&before).unwrap(),
                pixels_of_webp(&after).unwrap(),
            );
            assert!(look_the_same(&one, &other), "{color:?}");
        }
    }

    #[test]
    fn a_png_that_would_lose_something_stays() {
        let turned = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let upright = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0";
        for (kind, data, lost) in [
            (*b"iCCP", &b"x\0\0x"[..], "colour profile"),
            (*b"gAMA", &[0, 0, 0xb1, 0x8f], "colour profile"),
            (*b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0], "animated"),
            (*b"eXIf", turned, "turn"),
            (*b"tEXt", b"Copyright\0x", "author"),
            (*b"caBX", b"x", "does not know"),
        ] {
            let file = png(ColorType::Rgb, BitDepth::Eight, &[(kind, data)]);
            let said = as_webp(&file).unwrap_err();
            assert!(said.contains(lost), "{lost}: {said}");
        }
        let deep = png(ColorType::Rgb, BitDepth::Sixteen, &[]);
        assert!(as_webp(&deep).unwrap_err().contains("16 bits"));
        for (kind, data) in [(*b"eXIf", &upright[..]), (*b"tEXt", b"Software\0x")] {
            let file = png(ColorType::Rgb, BitDepth::Eight, &[(kind, data)]);
            drop(as_webp(&file).unwrap());
        }
    }

    #[test]
    fn one_other_pixel_is_seen_and_a_hidden_colour_is_not() {
        let one = [1, 2, 3, 255, 9, 9, 9, 0];
        assert!(look_the_same(&one, &[1, 2, 3, 255, 0, 0, 0, 0]));
        assert!(!look_the_same(&one, &[1, 2, 4, 255, 9, 9, 9, 0]));
        assert!(!look_the_same(&one, &one[..4]));
    }

    #[test]
    fn a_half_transparent_colour_that_is_rounded_up_is_drawn_otherwise() {
        assert!(is_drawn_the_same(&[
            9, 200, 3, 255, 7, 7, 7, 0, 0, 0, 0, 77
        ]));
        assert!(is_drawn_the_same(&[255, 255, 255, 77, 1, 1, 1, 127]));
        assert!(!is_drawn_the_same(&[1, 1, 1, 128]));
    }
}
