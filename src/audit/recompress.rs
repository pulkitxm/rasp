use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Cursor;

use memchr::memmem;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

use super::image_size::{
    ImageSize, PngChunk, essential_exif, image_size, jpeg_exif, jpeg_segments, png_chunks,
};
use super::jpeg_encode::{JpegOptions, encode_jpeg, luma_steps};

const MAX_PIXELS: u64 = 100_000_000;
const MIN_SAVING: usize = 4096;
const MIN_SIMILARITY: f64 = 0.95;
const QUALITIES: [u16; 4] = [84, 88, 92, 94];
const WASTEFUL_QUALITY: u16 = 95;
const ROOM: [usize; 3] = [8, 10, 11];
const SHAPE_ERRORS: [(usize, usize); 3] = [(64, 9), (16, 10), (4, 12)];
const PNG_EFFORT_PIXELS: usize = 4_000_000;

#[derive(Debug, Clone)]
pub(crate) struct Recompressed {
    pub(crate) bytes: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) similarity: f64,
}

pub(crate) fn recompress(bytes: &[u8], target: Option<ImageSize>) -> Option<Recompressed> {
    let natural = image_size(bytes)?;
    if u64::from(natural.width) * u64::from(natural.height) > MAX_PIXELS {
        return None;
    }
    let (bytes_out, similarity) = if bytes.starts_with(b"\x89PNG") {
        recompress_png(bytes, natural, target, budget(bytes)?)?
    } else if bytes.starts_with(b"\xff\xd8") {
        recompress_jpeg(bytes, natural, target, budget(bytes)?)?
    } else {
        return None;
    };
    let size = image_size(&bytes_out)?;
    Some(Recompressed {
        bytes: bytes_out,
        width: size.width,
        height: size.height,
        similarity,
    })
}

fn budget(bytes: &[u8]) -> Option<usize> {
    let saving = MIN_SAVING.max(bytes.len().div_ceil(10));
    bytes.len().checked_sub(saving)
}

struct Raster {
    width: usize,
    height: usize,
    channels: usize,
    data: Vec<u8>,
}

impl Raster {
    const fn alpha(&self) -> bool {
        self.channels.is_multiple_of(2)
    }

    fn scaled(&self, size: Size) -> Option<Self> {
        ((self.width, self.height) != size).then(|| filtered(self, size, window))
    }

    fn cleaned(&self) -> Self {
        let mut data = self.data.clone();
        if self.alpha() {
            for pixel in data.chunks_exact_mut(self.channels) {
                if pixel.last() == Some(&0) {
                    pixel.fill(0);
                }
            }
        }
        Self { data, ..*self }
    }

    fn pixels(&self) -> impl Iterator<Item = [u8; 4]> {
        self.data
            .chunks_exact(self.channels)
            .map(|pixel| match *pixel {
                [gray] => [gray, gray, gray, 255],
                [gray, alpha] => [gray, gray, gray, alpha],
                [red, green, blue] => [red, green, blue, 255],
                [red, green, blue, alpha] => [red, green, blue, alpha],
                _ => [0; 4],
            })
    }
}

type Size = (usize, usize);

struct Plan {
    size: Option<Size>,
    shown: Vec<Size>,
}

fn plans(stored: Size, target: Option<ImageSize>, turned: bool) -> Option<Vec<Plan>> {
    let (width, height) = stored;
    let same = Plan {
        size: None,
        shown: Vec::new(),
    };
    let Some(target) = target else {
        return Some(vec![same]);
    };
    let sides = (
        usize::try_from(target.width).ok()?,
        usize::try_from(target.height).ok()?,
    );
    let wanted = if turned { (sides.1, sides.0) } else { sides };
    let wanted = (wanted.0.max(1), wanted.1.max(1));
    let shown = covering(stored, wanted);
    if !oversized(width, shown.0) {
        return Some(vec![same]);
    }
    let shares =
        [8, 7, 4].map(|share| ((shown.0 * share).div_ceil(8), (shown.1 * share).div_ceil(8)));
    let mut plans = Vec::<Plan>::new();
    for room in ROOM {
        let least = (shown.0 * room).div_ceil(8);
        let size = SHAPE_ERRORS.into_iter().find_map(|(share, reach)| {
            (least..=(least * reach).div_euclid(8).min(width - 1)).find_map(|across| {
                let down = (across * height * 2 + width).div_euclid(width * 2);
                let off = (down * width).abs_diff(across * height);
                let size = (across, down);
                let kept = off * share <= width.min(height)
                    && down >= wanted.1
                    && !oversized(across, covering(size, wanted).0);
                kept.then_some(size)
            })
        });
        let Some(size) = size else {
            continue;
        };
        if plans.iter().all(|plan| plan.size != Some(size)) {
            plans.push(Plan {
                size: Some(size),
                shown: shares.to_vec(),
            });
        }
    }
    plans.push(same);
    Some(plans)
}

const fn oversized(actual: usize, needed: usize) -> bool {
    actual * 2 > needed * 3
}

fn covering((width, height): Size, wanted: Size) -> Size {
    let across = wanted.0.max((wanted.1 * width).div_ceil(height));
    let down = wanted.1.max((wanted.0 * height).div_ceil(width));
    (across, down)
}

type Weights = (usize, Vec<f32>);

fn window(from: usize, to: usize) -> Vec<Weights> {
    let scale = real(from) / real(to);
    let reach = scale.max(1.0);
    (0..to)
        .map(|at| {
            let center = (real(at) + 0.5) * scale;
            let first = whole((center - reach).max(0.0));
            let last = whole((center + reach).ceil()).min(from);
            let weights = (first..last)
                .map(|source| hamming((real(source) + 0.5 - center) / reach))
                .collect::<Vec<_>>();
            let sum = weights.iter().sum::<f64>();
            (
                first,
                weights
                    .into_iter()
                    .map(|weight| narrow(weight / sum))
                    .collect(),
            )
        })
        .collect()
}

fn hamming(distance: f64) -> f64 {
    let turn = distance.abs() * std::f64::consts::PI;
    if turn >= std::f64::consts::PI {
        0.0
    } else if turn < 1e-9 {
        1.0
    } else {
        turn.sin() / turn * 0.46_f64.mul_add(turn.cos(), 0.54)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixel counts stay far below 2^52"
)]
const fn real(value: usize) -> f64 {
    value as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "callers pass a coordinate inside the image"
)]
const fn whole(value: f64) -> usize {
    value as usize
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a filter weight needs no more precision"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to a byte first"
)]
const fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

type Lanes = [f32; 4];

#[expect(
    clippy::suboptimal_flops,
    reason = "a fused multiply is a slow library call on x86-64"
)]
fn blend<'a>(samples: impl Iterator<Item = &'a Lanes>, weights: &[f32]) -> Lanes {
    let mut sum = Lanes::default();
    for (sample, &weight) in samples.zip(weights) {
        for (total, &value) in sum.iter_mut().zip(sample) {
            *total += value * weight;
        }
    }
    sum
}

fn filtered(
    source: &Raster,
    (width, height): Size,
    window: fn(usize, usize) -> Vec<Weights>,
) -> Raster {
    let alpha = source.alpha();
    let colors = if alpha {
        source.channels - 1
    } else {
        source.channels
    };
    let across = window(source.width, width);
    let mut rows = source.data.chunks_exact(source.width * source.channels);
    let mut kept = VecDeque::<Vec<Lanes>>::new();
    let mut top = 0;
    let mut data = Vec::with_capacity(width * height * source.channels);
    for (first, weights) in window(source.height, height) {
        while top + kept.len() < first + weights.len() {
            let Some(row) = rows.next() else {
                break;
            };
            let lanes = row
                .chunks_exact(source.channels)
                .map(|pixel| {
                    let opacity = match pixel.last() {
                        Some(&value) if alpha => f32::from(value) / 255.0,
                        _ => 1.0,
                    };
                    let mut lanes = [0.0, 0.0, 0.0, opacity];
                    for (lane, &value) in lanes.iter_mut().zip(pixel.iter().take(colors)) {
                        *lane = f32::from(value) * opacity;
                    }
                    lanes
                })
                .collect::<Vec<_>>();
            kept.push_back(
                across
                    .iter()
                    .map(|(start, weights)| {
                        blend(lanes.get(*start..).unwrap_or_default().iter(), weights)
                    })
                    .collect(),
            );
        }
        while top < first && kept.pop_front().is_some() {
            top += 1;
        }
        for column in 0..width {
            let sample = blend(kept.iter().filter_map(|row| row.get(column)), &weights);
            let opacity = sample.last().copied().unwrap_or(1.0);
            let undo = if opacity > 0.0 { opacity.recip() } else { 0.0 };
            data.extend(sample.iter().take(colors).map(|value| byte(value * undo)));
            if alpha {
                data.push(byte(opacity * 255.0));
            }
        }
    }
    Raster {
        width,
        height,
        channels: source.channels,
        data,
    }
}

fn drawn(source: &Raster, size: Size) -> Raster {
    let mut halved = None;
    loop {
        let from = halved.as_ref().unwrap_or(source);
        let next = (from.width.div_euclid(2), from.height.div_euclid(2));
        if next.0 < size.0 || next.1 < size.1 {
            return filtered(from, size, nearest);
        }
        halved = Some(filtered(from, next, average));
    }
}

fn nearest(from: usize, to: usize) -> Vec<Weights> {
    let scale = real(from) / real(to);
    (0..to)
        .map(|at| {
            let center = (real(at) + 0.5)
                .mul_add(scale, -0.5)
                .clamp(0.0, real(from - 1));
            let share = narrow(center.fract());
            let weights = if share > 0.0 {
                vec![1.0 - share, share]
            } else {
                vec![1.0]
            };
            (whole(center), weights)
        })
        .collect()
}

fn average(from: usize, to: usize) -> Vec<Weights> {
    let scale = real(from) / real(to);
    (0..to)
        .map(|at| {
            let (start, end) = (real(at) * scale, (real(at) + 1.0) * scale);
            let first = whole(start);
            let last = whole(end.ceil()).min(from);
            let weights = (first..last).map(|source| {
                let inside = (real(source) + 1.0).min(end) - real(source).max(start);
                narrow(inside / scale)
            });
            (first, weights.collect())
        })
        .collect()
}

const CELL: usize = 4;
const TILE: usize = 16;

type Moments = [f64; 5];

fn similarity(before: &Raster, after: &Raster) -> f64 {
    if before.pixels().eq(after.pixels()) {
        return 1.0;
    }
    let backdrops: &[f32] = if before.alpha() || after.alpha() {
        &[255.0, 0.0]
    } else {
        &[255.0]
    };
    let mixes = [
        [0.299, 0.587, 0.114, 0.0],
        [-0.168_736, -0.331_264, 0.5, 128.0],
        [0.5, -0.418_688, -0.081_312, 128.0],
    ];
    let gray = before.channels < 3 && after.channels < 3;
    let mut least = 1.0_f64;
    for &backdrop in backdrops {
        for mix in mixes.iter().take(if gray { 1 } else { 3 }) {
            let mut one = Plane::new(before, backdrop, mix);
            let mut two = Plane::new(after, backdrop, mix);
            least = least.min(one.similarity(&two));
            one = one.half();
            two = two.half();
            if one.width >= 2 * CELL && one.values.len() >= one.width * 2 * CELL {
                least = least.min(one.similarity(&two));
            }
        }
    }
    least
}

struct Plane {
    width: usize,
    values: Vec<f32>,
}

impl Plane {
    #[expect(
        clippy::suboptimal_flops,
        reason = "a fused multiply is a slow library call on x86-64"
    )]
    fn new(raster: &Raster, backdrop: f32, [red, green, blue, offset]: &Lanes) -> Self {
        let values = raster
            .pixels()
            .map(|pixel| {
                let [r, g, b, opacity] = pixel.map(f32::from);
                let opacity = opacity / 255.0;
                let over = |value: f32| value * opacity + backdrop * (1.0 - opacity);
                over(r) * red + over(g) * green + over(b) * blue + offset
            })
            .collect();
        Self {
            width: raster.width,
            values,
        }
    }

    fn half(&self) -> Self {
        let width = self.width.div_euclid(2).max(1);
        let mut values = Vec::with_capacity(self.values.len().div_ceil(4));
        for pair in self.values.chunks_exact(self.width * 2) {
            let (top, bottom) = pair.split_at(self.width);
            let halves = top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0);
            values.extend(halves.map(|(top, bottom)| top.iter().chain(bottom).sum::<f32>() * 0.25));
        }
        Self { width, values }
    }

    fn cells(&self, other: &Self) -> Vec<Vec<Moments>> {
        let rows = self.values.chunks_exact(self.width * CELL);
        rows.zip(other.values.chunks_exact(self.width * CELL))
            .map(|(one, two)| {
                let mut cells = vec![Moments::default(); self.width.div_euclid(CELL)];
                for (one, two) in one
                    .chunks_exact(self.width)
                    .zip(two.chunks_exact(self.width))
                {
                    let pairs = one.as_chunks::<CELL>().0.iter().zip(two.as_chunks().0);
                    for (cell, (one, two)) in cells.iter_mut().zip(pairs) {
                        observe(cell, one, two);
                    }
                }
                cells
            })
            .collect()
    }

    fn similarity(&self, other: &Self) -> f64 {
        let mut tiles = BTreeMap::<(usize, usize), (f64, f64)>::new();
        let cells = self.cells(other);
        for (y, rows) in cells.windows(2).enumerate() {
            let [top, bottom] = rows else {
                continue;
            };
            for (x, (top, bottom)) in top.windows(2).zip(bottom.windows(2)).enumerate() {
                let mut sums = [0.0; 5];
                for cell in top.iter().chain(bottom) {
                    for (sum, value) in sums.iter_mut().zip(cell) {
                        *sum += value;
                    }
                }
                let tile = tiles
                    .entry((y.div_euclid(TILE), x.div_euclid(TILE)))
                    .or_default();
                tile.0 += structure(sums);
                tile.1 += 1.0;
            }
        }
        tiles
            .values()
            .map(|(sum, count)| sum / count)
            .reduce(f64::min)
            .unwrap_or(0.0)
    }
}

fn observe(cell: &mut Moments, one: &[f32; CELL], two: &[f32; CELL]) {
    for (&a, &b) in one.iter().zip(two) {
        let (a, b) = (f64::from(a), f64::from(b));
        for (sum, value) in cell.iter_mut().zip([a, b, a * a, b * b, a * b]) {
            *sum += value;
        }
    }
}

#[expect(
    clippy::suboptimal_flops,
    reason = "a fused multiply is a slow library call on x86-64"
)]
fn structure(sums: Moments) -> f64 {
    let [a, b, aa, bb, ab] = sums.map(|sum| sum / 64.0);
    let light = 2.0 * a * b + 6.5025;
    let contrast = 2.0 * (ab - a * b) + 58.5225;
    let spread = (aa - a * a) + (bb - b * b) + 58.5225;
    light * contrast / ((a * a + b * b + 6.5025) * spread)
}

struct Judge<'a> {
    original: &'a Raster,
    reference: Option<Raster>,
    shown: Vec<(Size, Raster)>,
}

impl<'a> Judge<'a> {
    fn new(original: &'a Raster, plan: &Plan) -> Self {
        let reference = plan.size.and_then(|size| original.scaled(size));
        let shown = plan
            .shown
            .iter()
            .map(|&size| (size, drawn(original, size)))
            .collect();
        Self {
            original,
            reference,
            shown,
        }
    }

    fn score(&self, result: &Raster) -> f64 {
        let kept = similarity(self.reference.as_ref().unwrap_or(self.original), result);
        self.shown.iter().fold(kept, |least, (size, before)| {
            if least < MIN_SIMILARITY {
                least
            } else {
                least.min(similarity(before, &drawn(result, *size)))
            }
        })
    }
}

fn recompress_png(
    bytes: &[u8],
    natural: ImageSize,
    target: Option<ImageSize>,
    budget: usize,
) -> Option<(Vec<u8>, f64)> {
    let chunks = png_chunks(bytes)?;
    let kept = kept_chunks(&chunks)?;
    let original = decode_png(bytes)?;
    let stored = (original.width, original.height);
    let turned = usize::try_from(natural.width).ok()? != original.width;
    let color = chunks.first()?.data.get(9)? & 2 != 0;
    let profiled = chunks
        .iter()
        .any(|chunk| matches!(&chunk.kind, b"iCCP" | b"cICP"));
    let family = profiled.then_some(color);
    plans(stored, target, turned)?.iter().find_map(|plan| {
        let scaled = plan.size.and_then(|size| original.scaled(size));
        let result = scaled.as_ref().unwrap_or(&original).cleaned();
        let mut best = png_forms(&result, family)
            .iter()
            .filter_map(PngForm::encode)
            .min_by_key(Vec::len)?;
        let tail = best.split_off(best.len().min(33));
        best.extend(&kept);
        best.extend(tail);
        if best.len() > budget {
            return None;
        }
        let score = Judge::new(&original, plan).score(&decode_png(&best)?);
        (score >= MIN_SIMILARITY).then_some((best, score))
    })
}

fn kept_chunks(chunks: &[PngChunk<'_>]) -> Option<Vec<u8>> {
    let mut kept = Vec::new();
    for chunk in chunks {
        let exif;
        let data = match &chunk.kind {
            b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"tIME" | b"bKGD" | b"hIST"
            | b"sBIT" | b"pHYs" | b"iDOT" | b"vpAg" => continue,
            b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"cICP" | b"mDCV" | b"cLLI" => chunk.data,
            b"tEXt" | b"zTXt" | b"iTXt" => {
                let keyword = chunk.data.split(|&byte| byte == 0).next()?;
                if passing_note(keyword) {
                    continue;
                }
                chunk.data
            }
            b"eXIf" => {
                exif = essential_exif(chunk.data)?;
                if exif.is_empty() {
                    continue;
                }
                &exif
            }
            _ => return None,
        };
        let mut crc = flate2::Crc::new();
        crc.update(&chunk.kind);
        crc.update(data);
        kept.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
        kept.extend(chunk.kind);
        kept.extend(data);
        kept.extend(crc.sum().to_be_bytes());
    }
    Some(kept)
}

fn passing_note(keyword: &[u8]) -> bool {
    matches!(
        keyword,
        b"Software" | b"Creation Time" | b"XML:com.adobe.xmp" | b"Comment"
    ) || keyword.starts_with(b"date:")
        || keyword.starts_with(b"Raw profile type")
}

fn decode_png(bytes: &[u8]) -> Option<Raster> {
    let limits = png::Limits { bytes: usize::MAX };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    reader.finish().ok()?;
    data.truncate(info.buffer_size());
    if info.bit_depth == png::BitDepth::Sixteen {
        let exact = data
            .as_chunks::<2>()
            .0
            .iter()
            .all(|sample| sample.first() == sample.last());
        if !exact {
            return None;
        }
        data = data.into_iter().step_by(2).collect();
    }
    Some(Raster {
        width: usize::try_from(info.width).ok()?,
        height: usize::try_from(info.height).ok()?,
        channels: info.color_type.samples(),
        data,
    })
}

struct PngForm {
    width: usize,
    height: usize,
    color: png::ColorType,
    depth: png::BitDepth,
    data: Vec<u8>,
    palette: Vec<u8>,
    opacity: Vec<u8>,
}

impl PngForm {
    fn encode(&self) -> Option<Vec<u8>> {
        let all = [
            png::Filter::NoFilter,
            png::Filter::Adaptive,
            png::Filter::Paeth,
            png::Filter::Sub,
            png::Filter::Up,
        ];
        let packed = self.color == png::ColorType::Indexed || self.depth != png::BitDepth::Eight;
        let tried = if packed || self.width * self.height > PNG_EFFORT_PIXELS {
            2
        } else {
            5
        };
        all.iter()
            .take(tried)
            .filter_map(|&filter| self.write(filter))
            .min_by_key(Vec::len)
    }

    fn write(&self, filter: png::Filter) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let (width, height) = (
            u32::try_from(self.width).ok()?,
            u32::try_from(self.height).ok()?,
        );
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(self.color);
        encoder.set_depth(self.depth);
        encoder.set_deflate_compression(png::DeflateCompression::Level(9));
        encoder.set_filter(filter);
        if self.color == png::ColorType::Indexed {
            encoder.set_palette(&*self.palette);
            if !self.opacity.is_empty() {
                encoder.set_trns(&*self.opacity);
            }
        }
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&self.data).ok()?;
        writer.finish().ok()?;
        Some(out)
    }
}

fn png_forms(raster: &Raster, family: Option<bool>) -> Vec<PngForm> {
    let opaque = raster.pixels().all(|pixel| pixel.last() == Some(&255));
    let gray = family != Some(true)
        && raster
            .pixels()
            .all(|[red, green, blue, _]| red == green && green == blue);
    let take = |[red, green, blue, alpha]: [u8; 4]| match (gray, opaque) {
        (true, true) => vec![red],
        (true, false) => vec![red, alpha],
        (false, true) => vec![red, green, blue],
        (false, false) => vec![red, green, blue, alpha],
    };
    let color = match (gray, opaque) {
        (true, true) => png::ColorType::Grayscale,
        (true, false) => png::ColorType::GrayscaleAlpha,
        (false, true) => png::ColorType::Rgb,
        (false, false) => png::ColorType::Rgba,
    };
    let form = |color, depth, data| PngForm {
        width: raster.width,
        height: raster.height,
        color,
        depth,
        data,
        palette: Vec::new(),
        opacity: Vec::new(),
    };
    let plain = raster.pixels().flat_map(take).collect::<Vec<_>>();
    let mut forms = Vec::new();
    if color == png::ColorType::Grayscale {
        let levels = [
            (png::BitDepth::One, 1, 255),
            (png::BitDepth::Two, 2, 85),
            (png::BitDepth::Four, 4, 17),
        ];
        if let Some((depth, bits, step)) = levels
            .into_iter()
            .find(|level| plain.iter().all(|value| value.is_multiple_of(level.2)))
        {
            let values = plain.iter().map(|value| value.div_euclid(step));
            forms.push(form(color, depth, packed(values, raster.width, bits)));
        }
    }
    if family != Some(false)
        && let Some(palette) = palette(raster)
    {
        let (depth, bits) = match palette.len() {
            0..=2 => (png::BitDepth::One, 1),
            3..=4 => (png::BitDepth::Two, 2),
            5..=16 => (png::BitDepth::Four, 4),
            _ => (png::BitDepth::Eight, 8),
        };
        let places = (0_u8..=255).zip(&palette).map(|(at, &pixel)| (pixel, at));
        let places = places.collect::<BTreeMap<_, _>>();
        let values = raster
            .pixels()
            .map(|pixel| places.get(&pixel).copied().unwrap_or(0));
        let mut indexed = form(
            png::ColorType::Indexed,
            depth,
            packed(values, raster.width, bits),
        );
        indexed.palette = palette
            .iter()
            .flat_map(|&[red, green, blue, _]| [red, green, blue])
            .collect();
        let clear = palette
            .iter()
            .take_while(|pixel| pixel.last() != Some(&255));
        indexed.opacity = clear.filter_map(|pixel| pixel.last().copied()).collect();
        forms.push(indexed);
    }
    forms.push(form(color, png::BitDepth::Eight, plain));
    forms
}

fn palette(raster: &Raster) -> Option<Vec<[u8; 4]>> {
    let mut found = BTreeSet::new();
    let mut last = None;
    for pixel in raster.pixels() {
        if last.replace(pixel) != Some(pixel) {
            let _new = found.insert(pixel);
            if found.len() > 256 {
                return None;
            }
        }
    }
    let mut palette = found.into_iter().collect::<Vec<_>>();
    palette.sort_by_key(|&[red, green, blue, alpha]| {
        let light = 3 * u32::from(red) + 6 * u32::from(green) + u32::from(blue);
        (alpha, light, red, green, blue)
    });
    Some(palette)
}

fn packed(values: impl Iterator<Item = u8>, width: usize, bits: u8) -> Vec<u8> {
    if bits == 8 {
        return values.collect();
    }
    let mut out = Vec::new();
    let mut held = 0_u8;
    let mut used = 0;
    for (at, value) in values.enumerate() {
        used += bits;
        held |= value << (8 - used);
        if used == 8 || (at + 1).is_multiple_of(width) {
            out.push(held);
            held = 0;
            used = 0;
        }
    }
    out
}

fn recompress_jpeg(
    bytes: &[u8],
    natural: ImageSize,
    target: Option<ImageSize>,
    budget: usize,
) -> Option<(Vec<u8>, f64)> {
    let (segments, _) = jpeg_segments(bytes)?;
    let frame = segments
        .iter()
        .find(|(marker, _)| matches!(marker, 0xc0..=0xc2))?
        .1;
    let parts = frame.get(6..)?.as_chunks::<3>().0;
    let kept = kept_segments(&segments, parts)?;
    let original = decode_jpeg(bytes, parts.len())?;
    let stored = (original.width, original.height);
    let raw = (
        usize::try_from(natural.width).ok()?,
        usize::try_from(natural.height).ok()?,
    );
    let turned = raw != stored;
    if turned && (raw.1, raw.0) != stored {
        return None;
    }
    let wasteful = quantizer_steps(&segments)? <= luma_steps(WASTEFUL_QUALITY);
    let subsampled = parts.first()?.get(1) != Some(&0x11);
    let plans = plans(stored, target, turned)?;
    let shrinks = plans.len() > 1;
    plans.iter().find_map(|plan| {
        if plan.size.is_none() && (shrinks || !wasteful) {
            return None;
        }
        let scaled = plan.size.and_then(|size| original.scaled(size));
        let result = scaled.as_ref().unwrap_or(&original);
        let judge = Judge::new(&original, plan);
        let halves: &[bool] = match parts.len() {
            1 => &[false],
            _ if plan.size.is_none() && subsampled => &[true],
            _ => &[true, false],
        };
        let mut best = None;
        for &half_color in halves {
            let most = best
                .as_ref()
                .map_or(budget, |(least, _): &(Vec<u8>, f64)| least.len() - 1);
            best = smallest_jpeg(result, &kept, half_color, most, &judge).or(best);
        }
        best
    })
}

fn smallest_jpeg(
    result: &Raster,
    kept: &[u8],
    half_color: bool,
    budget: usize,
    judge: &Judge<'_>,
) -> Option<(Vec<u8>, f64)> {
    for quality in QUALITIES {
        let options = JpegOptions {
            quality,
            half_color,
        };
        let size = (result.width, result.height);
        let mut written = encode_jpeg(&result.data, size, result.channels, options)?;
        let tail = written.split_off(20);
        written.extend(kept);
        written.extend(tail);
        if written.len() > budget {
            return None;
        }
        let score = judge.score(&decode_jpeg(&written, result.channels)?);
        if score >= MIN_SIMILARITY {
            return Some((written, score));
        }
    }
    None
}

fn kept_segments(segments: &[(u8, &[u8])], parts: &[[u8; 3]]) -> Option<Vec<u8>> {
    let names = parts.iter().map(|part| part[0]).collect::<Vec<_>>();
    let factors = parts.iter().map(|part| part[1]).collect::<Vec<_>>();
    let common = match *factors {
        [_] => true,
        [luma, one, two] => matches!(luma, 0x11 | 0x12 | 0x21 | 0x22) && one == 0x11 && two == 0x11,
        _ => false,
    };
    if !common || names == *b"RGB" {
        return None;
    }
    let mut kept = Vec::new();
    for &(marker, segment) in segments {
        let exif;
        let data = match marker {
            0xe1 => match jpeg_exif((marker, segment)) {
                Some(data) => {
                    exif = [b"Exif\0\0", &*essential_exif(data)?].concat();
                    if exif.len() == 6 {
                        continue;
                    }
                    &exif
                }
                None if memmem::find(segment, b"hdrgm").is_some() => return None,
                None if credited(segment) => segment,
                None => continue,
            },
            0xe2 if segment.starts_with(b"ICC_PROFILE\0") => segment,
            0xe2 if segment.starts_with(b"FPXR\0") => continue,
            0xe2 | 0xeb => return None,
            0xee if segment.starts_with(b"Adobe") => {
                if segment.get(11) != Some(&1) && parts.len() == 3 {
                    return None;
                }
                continue;
            }
            0xfe => segment,
            _ => continue,
        };
        kept.extend([0xff, marker]);
        kept.extend(u16::try_from(data.len() + 2).ok()?.to_be_bytes());
        kept.extend(data);
    }
    Some(kept)
}

fn credited(segment: &[u8]) -> bool {
    [&b"dc:rights"[..], b"xmpRights:", b"photoshop:Credit"]
        .iter()
        .any(|name| memmem::find(segment, name).is_some())
}

fn quantizer_steps(segments: &[(u8, &[u8])]) -> Option<u32> {
    let tables = segments.iter().filter(|(marker, _)| *marker == 0xdb);
    for (_, segment) in tables {
        let mut rest = *segment;
        while let Some((&kind, next)) = rest.split_first() {
            let width = if kind < 16 { 1 } else { 2 };
            let (steps, after) = next.split_at_checked(64 * width)?;
            rest = after;
            if kind.trailing_zeros() >= 4 {
                let steps = steps.chunks_exact(width);
                return Some(
                    steps
                        .map(|step| step.iter().fold(0, |sum, &byte| sum << 8 | u32::from(byte)))
                        .sum(),
                );
            }
        }
    }
    None
}

fn decode_jpeg(bytes: &[u8], components: usize) -> Option<Raster> {
    let space = if components == 1 {
        ColorSpace::Luma
    } else {
        ColorSpace::RGB
    };
    let options = DecoderOptions::default()
        .set_max_width(65_535)
        .set_max_height(65_535)
        .set_strict_mode(true)
        .jpeg_set_out_colorspace(space);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(Cursor::new(bytes), options);
    let data = decoder.decode().ok()?;
    let (width, height) = decoder.dimensions()?;
    (data.len() == width * height * components).then_some(Raster {
        width,
        height,
        channels: components,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(width: u32, height: u32) -> Option<ImageSize> {
        (width > 0).then_some(ImageSize { width, height })
    }

    fn scene(width: usize, height: usize, channels: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for at in 0..width * height {
            let (across, down) = (at.rem_euclid(width), at.div_euclid(width));
            let (across, down) = (real(across) / 41.0, real(down) / 29.0);
            let near = (across - 4.0).hypot(down - 5.0) < 3.0;
            let mut pixel = [0, 1, 2, 3].map(|channel| {
                let wave = (across + f64::from(channel)).sin() + (down * 1.3).cos();
                byte(narrow(wave.mul_add(50.0, if near { 160.0 } else { 110.0 })))
            });
            if channels.is_multiple_of(2) {
                pixel[channels - 1] = if near { 255 } else { 0 };
            }
            out.extend(&pixel[..channels]);
        }
        out
    }

    fn png(size: (u32, u32), color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, size.0, size.1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        out
    }

    fn rgb_png(width: u32, height: u32) -> Vec<u8> {
        let data = scene(width as usize, height as usize, 3);
        png(
            (width, height),
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &data,
        )
    }

    fn with_chunk(mut file: Vec<u8>, kind: &[u8], data: &[u8]) -> Vec<u8> {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        let chunk = [&length, kind, data, &crc.sum().to_be_bytes()].concat();
        let tail = file.split_off(33);
        [file, chunk, tail].concat()
    }

    fn jpeg(width: usize, height: usize, quality: u16, extra: &[(u8, &[u8])]) -> Vec<u8> {
        let options = JpegOptions {
            quality,
            half_color: false,
        };
        let mut file = encode_jpeg(&scene(width, height, 3), (width, height), 3, options).unwrap();
        let tail = file.split_off(20);
        for (marker, data) in extra {
            file.extend([0xff, *marker]);
            file.extend(u16::try_from(data.len() + 2).unwrap().to_be_bytes());
            file.extend(*data);
        }
        [file, tail].concat()
    }

    fn settled(bytes: &[u8], target: Option<ImageSize>) -> Recompressed {
        let result = recompress(bytes, target).unwrap();
        assert!(result.similarity >= MIN_SIMILARITY);
        assert!(result.bytes.len() <= bytes.len() - MIN_SAVING.max(bytes.len().div_euclid(10)));
        assert_eq!(
            image_size(&result.bytes),
            self::target(result.width, result.height)
        );
        assert!(recompress(&result.bytes, target).is_none());
        assert!(recompress(&result.bytes, None).is_none());
        result
    }

    #[test]
    fn rewrites_png_without_loss() {
        let file = rgb_png(300, 200);
        let result = settled(&file, None);
        assert_eq!((result.width, result.height), (300, 200));
        assert_eq!(decode_png(&result.bytes).unwrap().data, scene(300, 200, 3));
    }

    #[test]
    fn stores_few_colors_as_a_palette() {
        for (colors, depth) in [(2, 1), (4, 2), (16, 4), (200, 8)] {
            let data = (0..90_000_u32)
                .flat_map(|at| {
                    let level = u8::try_from(at.wrapping_mul(2_654_435_761) >> 16 & 0xff).unwrap();
                    [level % colors, 40, 90]
                })
                .collect::<Vec<_>>();
            let file = png((300, 300), png::ColorType::Rgb, png::BitDepth::Eight, &data);
            let result = settled(&file, None);
            assert_eq!(result.bytes[24..26], [depth, 3]);
            assert_eq!(decode_png(&result.bytes).unwrap().data, data);
        }
    }

    #[test]
    fn shrinks_png_and_keeps_transparency() {
        let data = scene(600, 400, 4);
        let file = png(
            (600, 400),
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            &data,
        );
        let result = settled(&file, target(300, 200));
        assert_eq!((result.width, result.height), (300, 200));
        let small = decode_png(&result.bytes).unwrap();
        assert_eq!(small.channels, 4);
        let edge = small
            .data
            .chunks(4)
            .filter(|pixel| !matches!(pixel[3], 0 | 255));
        assert!(edge.clone().count() > 10);
        assert!(
            edge.into_iter().all(|pixel| pixel[0] > 40),
            "no dark fringe"
        );
    }

    #[test]
    fn never_enlarges() {
        let file = rgb_png(300, 200);
        for wanted in [
            target(300, 200),
            target(900, 600),
            target(u32::MAX, u32::MAX),
        ] {
            assert_eq!(settled(&file, wanted).width, 300);
        }
    }

    #[test]
    fn keeps_color_chunks_and_author_text() {
        let mut file = with_chunk(rgb_png(300, 200), b"gAMA", &45_455_u32.to_be_bytes());
        file = with_chunk(file, b"iCCP", b"name\0\0profile");
        file = with_chunk(file, b"tEXt", b"mxfile\0diagram source");
        file = with_chunk(file, b"tEXt", b"Software\0paint");
        let result = settled(&file, target(150, 100));
        let kinds = png_chunks(&result.bytes).unwrap();
        let find = |kind: &[u8; 4]| {
            kinds
                .iter()
                .filter(|chunk| chunk.kind == *kind)
                .map(|chunk| chunk.data)
                .collect::<Vec<_>>()
        };
        assert_eq!(find(b"gAMA"), [45_455_u32.to_be_bytes().as_slice()]);
        assert_eq!(find(b"iCCP"), [b"name\0\0profile"]);
        assert_eq!(find(b"tEXt"), [b"mxfile\0diagram source"]);
    }

    #[test]
    fn keeps_the_color_family_of_a_profile() {
        let data = scene(300, 200, 1);
        let color = data
            .iter()
            .flat_map(|&level| [level; 3])
            .collect::<Vec<_>>();
        let file = png(
            (300, 200),
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &color,
        );
        assert_eq!(settled(&file, None).bytes[25], 0);
        let profiled = with_chunk(file, b"iCCP", b"name\0\0profile");
        assert_ne!(settled(&profiled, None).bytes[25], 0);
        let gray = png(
            (300, 200),
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &data,
        );
        let profiled = with_chunk(gray, b"iCCP", b"name\0\0profile");
        assert_eq!(settled(&profiled, None).bytes[25], 0);
    }

    #[test]
    fn refuses_png_it_would_damage() {
        let file = rgb_png(300, 200);
        assert!(recompress(&with_chunk(file.clone(), b"acTL", &[0; 8]), None).is_none());
        assert!(recompress(&with_chunk(file, b"mkBF", &[0; 8]), None).is_none());
        let data = scene(300, 200, 3);
        let deep = data
            .iter()
            .flat_map(|&level| [level, 1])
            .collect::<Vec<_>>();
        let file = png(
            (300, 200),
            png::ColorType::Rgb,
            png::BitDepth::Sixteen,
            &deep,
        );
        assert!(recompress(&file, None).is_none());
        let doubled = data
            .iter()
            .flat_map(|&level| [level; 2])
            .collect::<Vec<_>>();
        let file = png(
            (300, 200),
            png::ColorType::Rgb,
            png::BitDepth::Sixteen,
            &doubled,
        );
        assert_eq!(decode_png(&settled(&file, None).bytes).unwrap().data, data);
    }

    #[test]
    fn lowers_wasteful_jpeg_quality_once() {
        let result = settled(&jpeg(600, 400, 100, &[]), None);
        assert_eq!((result.width, result.height), (600, 400));
        assert!(recompress(&jpeg(600, 400, 92, &[]), None).is_none());
    }

    #[test]
    fn shrinks_jpeg_and_keeps_its_direction() {
        let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let profile = b"ICC_PROFILE\0\x01\x01data";
        let file = jpeg(
            900,
            600,
            97,
            &[
                (0xe1, exif),
                (0xe2, profile),
                (0xe1, b"http://ns.adobe.com"),
            ],
        );
        let result = settled(&file, target(200, 300));
        assert_eq!((result.width, result.height), (200, 300));
        let (segments, _) = jpeg_segments(&result.bytes).unwrap();
        let kept = segments
            .iter()
            .filter(|(marker, _)| matches!(marker, 0xe1..=0xef));
        assert_eq!(
            kept.map(|(_, data)| *data).collect::<Vec<_>>(),
            [exif.as_slice(), profile]
        );
    }

    #[test]
    fn refuses_jpeg_it_would_damage() {
        for extra in [
            (0xe2, b"MPF\0II*\0".as_slice()),
            (0xeb, b"JP"),
            (0xe1, b"http://ns.adobe.com/xap/1.0/\0hdrgm:Version"),
            (0xee, b"Adobe\0\x64\0\0\0\0\0"),
        ] {
            assert!(recompress(&jpeg(900, 600, 97, &[extra]), target(300, 200)).is_none());
        }
    }

    fn assert_settles(stored: Size, wide: usize) {
        let (width, height) = stored;
        let high = (wide * height).div_ceil(width);
        let wanted = target(u32::try_from(wide).unwrap(), u32::try_from(high).unwrap());
        for size in plans(stored, wanted, false)
            .unwrap()
            .iter()
            .filter_map(|plan| plan.size)
        {
            let again = plans(size, wanted, false).unwrap();
            assert!(again.iter().all(|plan| plan.size.is_none()));
            assert!(size.0 >= wide && size.0 < width && size.1 >= high && size.1 <= height);
            assert!((size.1 * width).abs_diff(size.0 * height) * 4 <= width.min(height));
        }
    }

    #[test]
    fn plans_settle_after_one_run() {
        for width in (1..700).step_by(13) {
            for height in (1..700).step_by(17) {
                for wide in (1..=width).step_by(11) {
                    assert_settles((width, height), wide);
                }
            }
        }
    }

    #[test]
    fn similarity_sees_a_small_change() {
        let raster = |data| Raster {
            width: 256,
            height: 256,
            channels: 3,
            data,
        };
        let before = scene(256, 256, 3);
        let mut after = before.clone();
        for row in 100..116 {
            for column in 100..116 {
                after[(row * 256 + column) * 3] ^= 0x40;
            }
        }
        let before = raster(before);
        assert!((similarity(&before, &before) - 1.0).abs() < 1e-9);
        assert!(similarity(&before, &raster(after)) < MIN_SIMILARITY);
    }

    #[test]
    fn survives_damaged_files() {
        let files = [rgb_png(90, 70), jpeg(90, 70, 98, &[])];
        for file in &files {
            for at in (0..file.len()).step_by(file.len().div_ceil(300)) {
                let _cut = recompress(&file[..at], target(9, 7));
                for value in [0, 0x7f, 0xff] {
                    let mut damaged = file.clone();
                    damaged[at] = value;
                    let _changed = recompress(&damaged, target(9, 7));
                }
            }
        }
    }
}
