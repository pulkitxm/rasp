use std::cmp::Reverse;
use std::collections::BinaryHeap;

const LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const NEVER_USED: usize = 256;
const LONGEST_CODE: usize = 16;

type Block = [i16; 64];
type Matrix = [[f32; 8]; 8];

#[derive(Debug, Clone, Copy)]
pub(crate) struct JpegOptions {
    pub(crate) quality: u16,
    pub(crate) half_color: bool,
}

pub(crate) fn luma_steps(quality: u16) -> u32 {
    table(&LUMA, quality)
        .iter()
        .map(|&step| u32::from(step))
        .sum()
}

pub(crate) fn encode_jpeg(
    pixels: &[u8],
    (width, height): (usize, usize),
    channels: usize,
    options: JpegOptions,
) -> Option<Vec<u8>> {
    let color = channels == 3;
    let length = width.checked_mul(height)?.checked_mul(channels)?;
    if pixels.len() != length || length == 0 || !matches!(channels, 1 | 3) {
        return None;
    }
    let sides = [u16::try_from(height).ok()?, u16::try_from(width).ok()?];
    let tables = [
        table(&LUMA, options.quality),
        table(&CHROMA, options.quality),
    ];
    let scale = if color && options.half_color { 2 } else { 1 };
    let grid = (width.div_ceil(8 * scale), height.div_ceil(8 * scale));
    let basis = cosines();
    let planes = (0..channels)
        .map(|channel| {
            let source = Plane {
                pixels,
                width,
                height,
                channels,
                channel,
            };
            let own = if channel == 0 { scale } else { 1 };
            let blocks = (grid.0 * own, grid.1 * own);
            let shrink = if channel == 0 { 1 } else { scale };
            Some(transform(
                &source,
                blocks,
                shrink,
                tables.get(channel.min(1))?,
                &basis,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let order = scan_order(&planes, grid, scale);
    let codes = codes(&order, if color { 2 } else { 1 })?;

    let mut out = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0".to_vec();
    for (id, table) in (0..).zip(&tables).take(channels.min(2)) {
        out.extend([0xff, 0xdb, 0, 67, id]);
        out.extend(
            ZIGZAG
                .iter()
                .filter_map(|&at| u8::try_from(*table.get(at)?).ok()),
        );
    }
    let count = u8::try_from(channels).ok()?;
    out.extend([0xff, 0xc0, 0, 8 + 3 * count, 8]);
    out.extend(sides.iter().flat_map(|side| side.to_be_bytes()));
    out.push(count);
    for id in 0..count {
        let factors = if id == 0 && scale == 2 { 0x22 } else { 0x11 };
        out.extend([id + 1, factors, id.min(1)]);
    }
    for (code, class) in codes.iter().zip([0x00, 0x10, 0x01, 0x11]) {
        out.extend([0xff, 0xc4]);
        out.extend(u16::try_from(19 + code.symbols.len()).ok()?.to_be_bytes());
        out.push(class);
        out.extend(code.counts);
        out.extend(&code.symbols);
    }
    out.extend([0xff, 0xda, 0, 6 + 2 * count, count]);
    for id in 0..count {
        out.extend([id + 1, id.min(1) * 0x11]);
    }
    out.extend([0, 63, 0]);
    write_scan(out, &order, &codes)
}

fn table(base: &[u16; 64], quality: u16) -> [u16; 64] {
    let quality = quality.clamp(50, 100);
    let scale = 200 - 2 * quality;
    base.map(|step| ((step * scale + 50).div_euclid(100)).clamp(1, 255))
}

fn cosines() -> Matrix {
    let mut rows = Matrix::default();
    for (frequency, row) in (0_u8..).zip(&mut rows) {
        let weight = if frequency == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        for (place, value) in (0_u8..).zip(row) {
            let turn = 2.0_f32.mul_add(f32::from(place), 1.0) * f32::from(frequency);
            *value = 0.5 * weight * (turn * std::f32::consts::PI / 16.0).cos();
        }
    }
    rows
}

struct Plane<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
    channels: usize,
    channel: usize,
}

impl Plane<'_> {
    fn row(&self, y: usize) -> impl Iterator<Item = f32> {
        let stride = self.width * self.channels;
        let start = y.min(self.height - 1) * stride;
        let row = self.pixels.get(start..start + stride).unwrap_or_default();
        row.chunks_exact(self.channels)
            .map(|pixel| match (pixel, self.channel) {
                (&[red, green, blue], 0) => mix([red, green, blue], [0.299, 0.587, 0.114]) - 128.0,
                (&[red, green, blue], 1) => mix([red, green, blue], [-0.168_736, -0.331_264, 0.5]),
                (&[red, green, blue], _) => mix([red, green, blue], [0.5, -0.418_688, -0.081_312]),
                (&[gray], _) => f32::from(gray) - 128.0,
                _ => 0.0,
            })
    }
}

fn mix(pixel: [u8; 3], weights: [f32; 3]) -> f32 {
    pixel
        .iter()
        .zip(weights)
        .map(|(&value, weight)| f32::from(value) * weight)
        .sum()
}

struct Blocks {
    across: usize,
    blocks: Vec<Block>,
}

fn transform(
    plane: &Plane<'_>,
    (across, down): (usize, usize),
    shrink: usize,
    table: &[u16; 64],
    basis: &Matrix,
) -> Blocks {
    let area = if shrink == 2 { 4.0 } else { 1.0 };
    let steps = table.map(|step| 1.0 / (area * f32::from(step)));
    let mut blocks = Vec::with_capacity(across * down);
    let mut band = vec![0.0_f32; across * 64];
    for row in 0..down {
        for (line, samples) in band.chunks_exact_mut(across * 8).enumerate() {
            samples.fill(0.0);
            for inner in 0..shrink {
                let mut source = plane.row((row * 8 + line) * shrink + inner);
                let mut last = 0.0;
                for sample in samples.iter_mut() {
                    for _ in 0..shrink {
                        last = source.next().unwrap_or(last);
                        *sample += last;
                    }
                }
            }
        }
        for column in 0..across {
            let mut block = Matrix::default();
            for (target, line) in block.iter_mut().zip(band.chunks_exact(across * 8)) {
                if let Some(samples) = line.get(column * 8..).and_then(<[f32]>::first_chunk) {
                    *target = *samples;
                }
            }
            blocks.push(quantized(&block, &steps, basis));
        }
    }
    Blocks { across, blocks }
}

#[expect(
    clippy::suboptimal_flops,
    reason = "a fused multiply is a slow library call on x86-64"
)]
fn half_transform(block: &Matrix, basis: &Matrix) -> Matrix {
    let mut out = Matrix::default();
    for (target, waves) in out.iter_mut().zip(basis) {
        for (samples, &wave) in block.iter().zip(waves) {
            for (value, &sample) in target.iter_mut().zip(samples) {
                *value += sample * wave;
            }
        }
    }
    out
}

fn turned(block: &Matrix) -> Matrix {
    let mut out = Matrix::default();
    for (y, row) in block.iter().enumerate() {
        for (target, &value) in out.iter_mut().zip(row) {
            if let Some(slot) = target.get_mut(y) {
                *slot = value;
            }
        }
    }
    out
}

fn quantized(block: &Matrix, steps: &[f32; 64], basis: &Matrix) -> Block {
    let waves = turned(&half_transform(
        &turned(&half_transform(block, basis)),
        basis,
    ));
    let waves = waves.as_flattened();
    let mut out = [0; 64];
    for (slot, &at) in out.iter_mut().zip(&ZIGZAG) {
        if let (Some(&wave), Some(&step)) = (waves.get(at), steps.get(at)) {
            *slot = whole(wave * step);
        }
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a quantized wave stays within 11 bits"
)]
const fn whole(value: f32) -> i16 {
    value.round() as i16
}

type Ordered<'a> = (usize, &'a Block);

fn scan_order(planes: &[Blocks], grid: (usize, usize), scale: usize) -> Vec<Ordered<'_>> {
    let mut order = Vec::new();
    for row in 0..grid.1 {
        for column in 0..grid.0 {
            for (id, plane) in planes.iter().enumerate() {
                let own = if id == 0 { scale } else { 1 };
                for y in row * own..(row + 1) * own {
                    let start = y * plane.across + column * own;
                    let blocks = plane.blocks.get(start..start + own).unwrap_or_default();
                    order.extend(blocks.iter().map(|block| (id, block)));
                }
            }
        }
    }
    order
}

const fn bits(value: i16) -> u8 {
    let size = value.unsigned_abs().bit_width();
    size.to_le_bytes()[0]
}

fn each_symbol(
    order: &[Ordered<'_>],
    mut take: impl FnMut(usize, u8, i16) -> Option<()>,
) -> Option<()> {
    let mut last = [0_i16; 3];
    for &(id, block) in order {
        let (&start, waves) = block.split_first()?;
        let last = last.get_mut(id)?;
        let step = start - std::mem::replace(last, start);
        let kind = id.min(1) * 2;
        take(kind, bits(step), step)?;
        let mut zeros = 0_u8;
        for &wave in waves {
            if wave == 0 {
                zeros += 1;
                continue;
            }
            while zeros > 15 {
                take(kind + 1, 0xf0, 0)?;
                zeros -= 16;
            }
            take(kind + 1, zeros << 4 | bits(wave), wave)?;
            zeros = 0;
        }
        if zeros > 0 {
            take(kind + 1, 0, 0)?;
        }
    }
    Some(())
}

struct Code {
    counts: [u8; 16],
    symbols: Vec<u8>,
    words: [(u16, u8); 256],
}

fn codes(order: &[Ordered<'_>], tables: usize) -> Option<Vec<Code>> {
    let mut seen = vec![[0_u64; NEVER_USED + 1]; tables * 2];
    each_symbol(order, |kind, symbol, _| {
        *seen.get_mut(kind)?.get_mut(usize::from(symbol))? += 1;
        Some(())
    })?;
    seen.iter().map(code).collect()
}

fn code(seen: &[u64; NEVER_USED + 1]) -> Option<Code> {
    let mut seen = *seen;
    *seen.last_mut()? = 1;
    let mut lengths = code_lengths(&seen)?;
    while lengths.iter().any(|&(length, _)| length > LONGEST_CODE) {
        for count in &mut seen {
            *count = count.div_ceil(2);
        }
        lengths = code_lengths(&seen)?;
    }
    let mut sorted = lengths
        .iter()
        .map(|&(length, _)| length)
        .collect::<Vec<_>>();
    sorted.sort_unstable();
    let mut order = lengths;
    order.sort_unstable_by_key(|&(length, symbol)| (symbol == NEVER_USED, length, symbol));
    let mut result = Code {
        counts: [0; 16],
        symbols: Vec::new(),
        words: [(0, 0); 256],
    };
    let mut word = 0_u32;
    let mut before = 0;
    for (length, (_, symbol)) in sorted.into_iter().zip(order) {
        word <<= length - before;
        before = length;
        if symbol != NEVER_USED {
            *result.counts.get_mut(length.checked_sub(1)?)? += 1;
            result.symbols.push(u8::try_from(symbol).ok()?);
            let entry = (u16::try_from(word).ok()?, u8::try_from(length).ok()?);
            *result.words.get_mut(symbol)? = entry;
        }
        word += 1;
    }
    Some(result)
}

fn code_lengths(seen: &[u64; NEVER_USED + 1]) -> Option<Vec<(usize, usize)>> {
    let mut parents = Vec::new();
    let mut symbols = Vec::new();
    let mut heap = BinaryHeap::new();
    for (symbol, &count) in seen.iter().enumerate().filter(|(_, count)| **count > 0) {
        heap.push(Reverse((count, parents.len())));
        parents.push(0);
        symbols.push(symbol);
    }
    while let (Some(Reverse((first, one))), Some(Reverse((second, two)))) = (heap.pop(), heap.pop())
    {
        let joined = parents.len();
        *parents.get_mut(one)? = joined;
        *parents.get_mut(two)? = joined;
        parents.push(joined);
        heap.push(Reverse((first + second, joined)));
    }
    let root = parents.len() - 1;
    let mut depths = vec![0_usize; parents.len()];
    for node in (0..root).rev() {
        let above = *depths.get(*parents.get(node)?)?;
        *depths.get_mut(node)? = above + 1;
    }
    Some(depths.into_iter().zip(symbols).collect())
}

fn write_scan(mut out: Vec<u8>, order: &[Ordered<'_>], codes: &[Code]) -> Option<Vec<u8>> {
    let mut held = 0_u64;
    let mut size = 0_u32;
    let flush = |out: &mut Vec<u8>, held: u64, size: &mut u32| {
        while *size >= 8 {
            *size -= 8;
            let byte = (held >> *size).to_le_bytes()[0];
            out.push(byte);
            if byte == 0xff {
                out.push(0);
            }
        }
    };
    each_symbol(order, |kind, symbol, value| {
        let &(word, length) = codes.get(kind)?.words.get(usize::from(symbol))?;
        if length == 0 {
            return None;
        }
        held = held << length | u64::from(word);
        size += u32::from(length);
        let extra = symbol & 15;
        let raw = if value < 0 {
            value.wrapping_sub(1)
        } else {
            value
        };
        let mask = (1_u16 << extra) - 1;
        held = held << extra | u64::from(raw.cast_unsigned() & mask);
        size += u32::from(extra);
        flush(&mut out, held, &mut size);
        Some(())
    })?;
    let padding = (8 - size % 8) % 8;
    held = held << padding | ((1 << padding) - 1);
    size += padding;
    flush(&mut out, held, &mut size);
    out.extend([0xff, 0xd9]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::DecoderOptions;

    fn decoded(bytes: &[u8], space: ColorSpace) -> Vec<u8> {
        let options = DecoderOptions::default()
            .set_strict_mode(true)
            .jpeg_set_out_colorspace(space);
        let source = std::io::Cursor::new(bytes);
        zune_jpeg::JpegDecoder::new_with_options(source, options)
            .decode()
            .unwrap()
    }

    fn waves(width: usize, height: usize, channels: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..height {
            for x in 0..width {
                for channel in 0..channels {
                    let level = 128 + (x * (channel + 2) + y * 3) % 90;
                    out.push(u8::try_from(level).unwrap());
                }
            }
        }
        out
    }

    #[test]
    fn writes_what_a_decoder_reads_back() {
        for (width, height) in [(1, 1), (7, 9), (8, 8), (16, 16), (17, 33), (100, 61)] {
            for (channels, space) in [(1, ColorSpace::Luma), (3, ColorSpace::RGB)] {
                for half_color in [false, true] {
                    let pixels = vec![200; width * height * channels];
                    let options = JpegOptions {
                        quality: 90,
                        half_color,
                    };
                    let file = encode_jpeg(&pixels, (width, height), channels, options).unwrap();
                    let back = decoded(&file, space);
                    assert_eq!(back.len(), pixels.len());
                    assert!(back.iter().all(|&value| value.abs_diff(200) <= 2));
                }
            }
        }
    }

    #[test]
    fn stays_close_at_high_quality() {
        let pixels = waves(97, 45, 3);
        let error = |quality| {
            let options = JpegOptions {
                quality,
                half_color: false,
            };
            let file = encode_jpeg(&pixels, (97, 45), 3, options).unwrap();
            let back = decoded(&file, ColorSpace::RGB);
            let total = back
                .iter()
                .zip(&pixels)
                .map(|(a, b)| u32::from(a.abs_diff(*b)));
            (total.sum::<u32>(), file.len())
        };
        let (best, large) = error(100);
        let (worse, small) = error(80);
        assert!(best < u32::try_from(pixels.len()).unwrap(), "{best}");
        assert!(best < worse && small < large);
    }

    #[test]
    fn refuses_pixels_that_do_not_fit() {
        let options = JpegOptions {
            quality: 90,
            half_color: false,
        };
        assert!(encode_jpeg(&[0; 5], (2, 1), 3, options).is_none());
        assert!(encode_jpeg(&[], (0, 1), 3, options).is_none());
        assert!(encode_jpeg(&[0; 4], (1, 1), 4, options).is_none());
        assert!(encode_jpeg(&vec![0; 65_536], (65_536, 1), 1, options).is_none());
    }

    #[test]
    fn keeps_codes_short_for_skewed_counts() {
        let mut seen = [0; NEVER_USED + 1];
        let mut count = 1_u64;
        for slot in seen.iter_mut().take(40) {
            *slot = count;
            count = count * 2 + 1;
        }
        let code = code(&seen).unwrap();
        assert_eq!(code.symbols.len(), 40);
        let used = code
            .counts
            .iter()
            .zip(1..)
            .map(|(&count, length)| u32::from(count) << (LONGEST_CODE - length));
        assert!(used.sum::<u32>() < 1 << LONGEST_CODE);
    }
}
