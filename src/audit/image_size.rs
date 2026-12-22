use memchr::memmem;
use quick_xml::events::{BytesDecl, BytesStart, BytesText, Event};
use quick_xml::name::{Namespace, NamespaceResolver, ResolveResult};
use quick_xml::reader::NsReader;
use quick_xml::{XmlVersion, events::BytesPI};

const MAX_SIDE: u32 = 65_500;
const MAX_PIXELS: u64 = (1 << 29) - 1;
const MAX_SVG_BYTES: usize = 8 << 20;
const MAX_SVG_DEPTH: usize = 200;
const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl ImageSize {
    fn new(width: u32, height: u32) -> Option<Self> {
        let sides = 1..=MAX_SIDE;
        let pixels = u64::from(width) * u64::from(height);
        (sides.contains(&width) && sides.contains(&height) && pixels <= MAX_PIXELS)
            .then_some(Self { width, height })
    }

    const fn turned(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }
}

pub(crate) fn image_size(bytes: &[u8]) -> Option<ImageSize> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png_size(bytes)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        jpeg_size(bytes)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        gif_size(bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        webp_size(bytes)
    } else if bytes.get(4..8) == Some(b"ftyp") {
        avif_size(bytes)
    } else if bytes.starts_with(b"BM") {
        bmp_size(bytes)
    } else {
        svg_size(bytes)
    }
}

fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk::<N>().copied()
}

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    array(bytes, at).map(u16::from_be_bytes)
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    array(bytes, at).map(u32::from_be_bytes)
}

fn le16(bytes: &[u8], at: usize) -> Option<u16> {
    array(bytes, at).map(u16::from_le_bytes)
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let [a, b, c] = array(bytes, at)?;
    Some(u32::from_le_bytes([a, b, c, 0]))
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    array(bytes, at).map(u32::from_le_bytes)
}

fn index(value: u32) -> Option<usize> {
    usize::try_from(value).ok()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PngChunk<'a> {
    pub(crate) kind: [u8; 4],
    pub(crate) data: &'a [u8],
}

pub(crate) fn png_chunks(bytes: &[u8]) -> Option<Vec<PngChunk<'_>>> {
    let mut rest = bytes.get(8..)?;
    let mut chunks = Vec::new();
    loop {
        let length = index(be32(rest, 0)?)?;
        let checked = rest.get(4..)?.get(..length.checked_add(4)?)?;
        let (kind, data) = checked.split_first_chunk::<4>()?;
        rest = rest.get(4 + checked.len()..)?;
        let mut crc = flate2::Crc::new();
        crc.update(checked);
        if be32(rest, 0)? != crc.sum() {
            return None;
        }
        rest = rest.get(4..)?;
        chunks.push(PngChunk { kind: *kind, data });
        if kind == b"IEND" {
            return Some(chunks);
        }
    }
}

fn png_size(bytes: &[u8]) -> Option<ImageSize> {
    let chunks = png_chunks(bytes)?;
    let (header, chunks) = chunks.split_first()?;
    if header.kind != *b"IHDR" || header.data.len() != 13 {
        return None;
    }
    let size = ImageSize::new(be32(header.data, 0)?, be32(header.data, 4)?)?;
    let [depth, color, compression, filter, interlace] = array(header.data, 8)?;
    let depths: &[u8] = match color {
        0 => &[1, 2, 4, 8, 16],
        2 | 4 | 6 => &[8, 16],
        3 => &[1, 2, 4, 8],
        _ => return None,
    };
    if !depths.contains(&depth) || compression != 0 || filter != 0 || interlace > 1 {
        return None;
    }
    let mut palette = color != 3;
    let mut pixels = false;
    let mut turned = None;
    for chunk in chunks {
        match &chunk.kind {
            b"IDAT" => pixels = palette,
            b"PLTE" => palette = true,
            b"eXIf" => {
                let turns = exif(chunk.data)?.turns();
                if turned.is_some() || pixels && turns {
                    return None;
                }
                turned = Some(turns);
            }
            [first, ..] if first.is_ascii_uppercase() && chunk.kind != *b"IEND" => return None,
            _ => {}
        }
    }
    pixels.then(|| {
        if turned == Some(true) {
            size.turned()
        } else {
            size
        }
    })
}

pub(crate) type JpegSegment<'a> = (u8, &'a [u8]);

pub(crate) fn jpeg_segments(bytes: &[u8]) -> Option<(Vec<JpegSegment<'_>>, &[u8])> {
    let mut rest = bytes.get(2..)?;
    let mut segments = Vec::new();
    loop {
        rest = rest.strip_prefix(b"\xff")?;
        while let Some(next) = rest.strip_prefix(b"\xff") {
            rest = next;
        }
        let (&marker, after) = rest.split_first()?;
        let (segment, next) = after.split_at_checked(usize::from(be16(after, 0)?))?;
        rest = next;
        segments.push((marker, segment.get(2..)?));
        if marker == 0xda {
            return Some((segments, rest));
        }
    }
}

pub(crate) fn jpeg_exif((marker, segment): JpegSegment<'_>) -> Option<&[u8]> {
    (marker == 0xe1 && segment.starts_with(b"Exif\0")).then(|| segment.get(6..).unwrap_or_default())
}

fn jpeg_size(bytes: &[u8]) -> Option<ImageSize> {
    let (segments, scan) = jpeg_segments(bytes)?;
    let mut frame = None;
    let mut metadata = None;
    for (marker, segment) in segments {
        match marker {
            0xc0..=0xc2 if frame.is_none() => frame = Some((jpeg_frame(segment)?, segment)),
            0xc4 | 0xdb if !jpeg_tables(marker, segment) => return None,
            0xda if !jpeg_scan(segment, frame?.1) => return None,
            0xe1 => {
                if let Some(data) = jpeg_exif((marker, segment)) {
                    once(&mut metadata, exif(data)?)?;
                }
            }
            0xc4 | 0xda | 0xdb | 0xdd | 0xfe | 0xe0 | 0xe2..=0xef => {}
            _ => return None,
        }
    }
    let _end = memmem::rfind(scan, b"\xff\xd9")?;
    let size = frame?.0;
    match metadata {
        None => Some(size),
        Some(exif) => {
            let size = exif.natural(size)?;
            Some(if exif.turns() { size.turned() } else { size })
        }
    }
}

fn jpeg_tables(marker: u8, mut data: &[u8]) -> bool {
    while let Some((&kind, rest)) = data.split_first() {
        let codes = rest.iter().take(16).map(|&count| usize::from(count));
        let length = if marker == 0xdb {
            64 << (kind >> 4 & 1)
        } else {
            16 + codes.sum::<usize>()
        };
        if kind >> 4 > 1 || kind & 15 > 3 || length > 16 + 256 {
            return false;
        }
        match rest.get(length..) {
            Some(next) => data = next,
            None => return false,
        }
    }
    true
}

fn jpeg_scan(scan: &[u8], frame: &[u8]) -> bool {
    let known = |id: u8| {
        let parts = frame.get(6..).unwrap_or_default();
        parts.as_chunks::<3>().0.iter().any(|part| part[0] == id)
    };
    scan.split_first().is_some_and(|(&count, rest)| {
        let parts = rest.get(..usize::from(count) * 2).unwrap_or_default();
        rest.len() == usize::from(count) * 2 + 3
            && parts.as_chunks::<2>().0.iter().all(|part| known(part[0]))
    })
}

fn jpeg_frame(segment: &[u8]) -> Option<ImageSize> {
    let [precision, _, _, _, _, components] = array(segment, 0)?;
    let parts = segment.get(6..)?;
    let sampled = parts.as_chunks::<3>().0.iter().all(|part| {
        part.get(1).is_some_and(|&factors| {
            (1..=4).contains(&(factors >> 4)) && (1..=4).contains(&(factors & 15))
        })
    });
    let complete = parts.len() == usize::from(components) * 3;
    if precision != 8 || !matches!(components, 1 | 3 | 4) || !complete || !sampled {
        return None;
    }
    ImageSize::new(u32::from(be16(segment, 3)?), u32::from(be16(segment, 1)?))
}

#[derive(Debug, Default)]
struct Exif {
    orientation: Option<u16>,
    unit: Option<u16>,
    resolution: (Option<f64>, Option<f64>),
    pixels: (Option<u32>, Option<u32>),
}

impl Exif {
    fn turns(&self) -> bool {
        self.orientation
            .is_some_and(|value| (5..=8).contains(&value))
    }

    fn natural(&self, size: ImageSize) -> Option<ImageSize> {
        let (Some(x), Some(y)) = self.resolution else {
            return Some(size);
        };
        let (Some(width), Some(height)) = self.pixels else {
            return Some(size);
        };
        let near = |pixels: u32, resolution: f64, stated: u32| {
            let shown = f64::from(pixels) * 72.0 / resolution;
            (shown.round() - f64::from(stated)).abs() <= 1.0
        };
        let states = ImageSize { width, height };
        if states == size || !near(size.width, x, width) || !near(size.height, y, height) {
            return Some(size);
        }
        let exact = |pixels: u32, resolution: f64, stated: u32| {
            (f64::from(pixels) * 72.0 / resolution - f64::from(stated)).abs() < 0.45
        };
        let certain =
            self.unit == Some(2) && exact(size.width, x, width) && exact(size.height, y, height);
        certain.then(|| ImageSize::new(width, height)).flatten()
    }
}

struct Tiff<'a> {
    data: &'a [u8],
    big: bool,
}

#[derive(Clone, Copy)]
struct TiffEntry {
    tag: u16,
    kind: u16,
    count: u32,
    at: usize,
}

impl Tiff<'_> {
    fn short(&self, at: usize) -> Option<u16> {
        if self.big {
            be16(self.data, at)
        } else {
            le16(self.data, at)
        }
    }

    fn long(&self, at: usize) -> Option<u32> {
        if self.big {
            be32(self.data, at)
        } else {
            le32(self.data, at)
        }
    }

    fn entries(&self, at: usize) -> Option<Vec<TiffEntry>> {
        (0..usize::from(self.short(at)?))
            .map(|entry| {
                let at = at.checked_add(2 + entry * 12)?;
                let _whole = array::<12>(self.data, at)?;
                Some(TiffEntry {
                    tag: self.short(at)?,
                    kind: self.short(at + 2)?,
                    count: self.long(at + 4)?,
                    at: at + 8,
                })
            })
            .collect()
    }

    fn integer(&self, entry: &TiffEntry) -> Option<u32> {
        match (entry.kind, entry.count) {
            (3, 1) => self.short(entry.at).map(u32::from),
            (4, 1) => self.long(entry.at),
            _ => None,
        }
    }

    fn word(&self, entry: &TiffEntry) -> Option<u16> {
        (entry.kind == 3)
            .then(|| self.integer(entry))
            .flatten()?
            .try_into()
            .ok()
    }

    fn ratio(&self, entry: &TiffEntry) -> Option<f64> {
        if (entry.kind, entry.count) != (5, 1) {
            return None;
        }
        let at = index(self.long(entry.at)?)?;
        let above = self.long(at)?;
        let below = self.long(at.checked_add(4)?)?;
        Some(f64::from(above) / f64::from(below))
    }
}

fn once<T>(slot: &mut Option<T>, value: T) -> Option<()> {
    slot.replace(value).is_none().then_some(())
}

fn exif(data: &[u8]) -> Option<Exif> {
    let big = match data.get(..4)? {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return None,
    };
    let tiff = Tiff { data, big };
    let mut found = Exif::default();
    let mut detail = None;
    for entry in tiff.entries(index(tiff.long(4)?)?)? {
        match entry.tag {
            0x112 => once(&mut found.orientation, tiff.word(&entry)?)?,
            0x11a => once(&mut found.resolution.0, tiff.ratio(&entry)?)?,
            0x11b => once(&mut found.resolution.1, tiff.ratio(&entry)?)?,
            0x128 => once(&mut found.unit, tiff.word(&entry)?)?,
            0x8769 => once(&mut detail, tiff.integer(&entry)?)?,
            0xa002 | 0xa003 => return None,
            _ => {}
        }
    }
    let Some(detail) = detail else {
        return Some(found);
    };
    for entry in tiff.entries(index(detail)?)? {
        match entry.tag {
            0xa002 => once(&mut found.pixels.0, tiff.integer(&entry)?)?,
            0xa003 => once(&mut found.pixels.1, tiff.integer(&entry)?)?,
            0x112 | 0x11a | 0x11b | 0x128 | 0x8769 => return None,
            _ => {}
        }
    }
    Some(found)
}

pub(crate) fn essential_exif(data: &[u8]) -> Option<Vec<u8>> {
    let read = exif(data)?;
    let tiff = Tiff {
        data,
        big: data.starts_with(b"MM"),
    };
    let mut fields = Vec::new();
    if let Some(orientation) = read.orientation.filter(|value| (2..=8).contains(value)) {
        fields.push((0x112_u16, 3_u16, orientation.to_le_bytes().to_vec()));
    }
    for entry in tiff.entries(index(tiff.long(4)?)?)? {
        if matches!(entry.tag, 0x13b | 0x8298) && entry.kind == 2 {
            let at = if entry.count > 4 {
                index(tiff.long(entry.at)?)?
            } else {
                entry.at
            };
            let text = data.get(at..)?.get(..index(entry.count)?)?;
            fields.push((entry.tag, 2, text.to_vec()));
        }
    }
    fields.sort_by_key(|field| field.0);
    if fields.is_empty() {
        return Some(Vec::new());
    }
    let mut kept = b"II*\0\x08\0\0\0".to_vec();
    kept.extend(u16::try_from(fields.len()).ok()?.to_le_bytes());
    let mut far = Vec::new();
    for (tag, kind, value) in &fields {
        let count = u32::try_from(if *kind == 3 { 1 } else { value.len() }).ok()?;
        kept.extend(tag.to_le_bytes());
        kept.extend(kind.to_le_bytes());
        kept.extend(count.to_le_bytes());
        if value.len() > 4 {
            let at = 8 + 2 + fields.len() * 12 + 4 + far.len();
            kept.extend(u32::try_from(at).ok()?.to_le_bytes());
            far.extend(value);
            far.resize(far.len().next_multiple_of(2), 0);
        } else {
            kept.extend(value);
            kept.resize(kept.len() + 4 - value.len(), 0);
        }
    }
    kept.extend([0; 4]);
    kept.extend(far);
    Some(kept)
}

fn gif_size(bytes: &[u8]) -> Option<ImageSize> {
    let table = |flags: u8| {
        if flags & 0x80 == 0 {
            0
        } else {
            3 << ((flags & 7) + 1)
        }
    };
    let screen = ImageSize::new(u32::from(le16(bytes, 6)?), u32::from(le16(bytes, 8)?))?;
    let mut rest = bytes.get(13 + table(*bytes.get(10)?)..)?;
    while let Some(extension) = rest.strip_prefix(b"\x21") {
        rest = gif_blocks(extension.get(1..)?)?;
    }
    let frame = rest.strip_prefix(b"\x2c")?;
    let edge = |offset: usize, side: usize| {
        let side = u32::from(le16(frame, side)?);
        (side > 0).then_some(u32::from(le16(frame, offset)?) + side)
    };
    let fits = edge(0, 4)? <= screen.width && edge(2, 6)? <= screen.height;
    let _end = gif_blocks(frame.get(10 + table(*frame.get(8)?)..)?)?;
    fits.then_some(screen)
}

fn gif_blocks(mut bytes: &[u8]) -> Option<&[u8]> {
    loop {
        let (&length, rest) = bytes.split_first()?;
        if length == 0 {
            return Some(rest);
        }
        bytes = rest.get(usize::from(length)..)?;
    }
}

fn webp_size(bytes: &[u8]) -> Option<ImageSize> {
    let mut rest = bytes
        .get(12..)?
        .get(..index(le32(bytes, 4)?)?.checked_sub(4)?)?;
    let mut canvas = None;
    let mut animated = false;
    let mut image = None;
    while !rest.is_empty() {
        let kind = array::<4>(rest, 0)?;
        let length = index(le32(rest, 4)?)?;
        let data = rest.get(8..)?.get(..length)?;
        rest = rest.get(8 + length + (length & 1)..).unwrap_or_default();
        match &kind {
            b"VP8X" if canvas.is_none() && image.is_none() => {
                animated = *data.first()? & 2 != 0;
                if *data.first()? & 0xc1 != 0 || data.len() != 10 {
                    return None;
                }
                canvas = Some(ImageSize::new(le24(data, 4)? + 1, le24(data, 7)? + 1)?);
            }
            b"VP8 " | b"VP8L" if animated || image.is_some() => return None,
            b"VP8 " => image = Some(vp8_size(data)?),
            b"VP8L" => image = Some(vp8l_size(data)?),
            b"ANMF" if animated => image = canvas,
            b"EXIF" => {
                let data = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
                if exif(data)?.turns() {
                    return None;
                }
            }
            b"ANMF" | b"VP8X" => return None,
            _ => {}
        }
    }
    let image = image?;
    canvas.is_none_or(|canvas| canvas == image).then_some(image)
}

fn vp8_size(data: &[u8]) -> Option<ImageSize> {
    let key = data.first()? & 1 == 0;
    let side = |at| Some(u32::from(le16(data, at)? & 0x3fff));
    (key && data.get(3..6) == Some(b"\x9d\x01\x2a"))
        .then(|| ImageSize::new(side(6)?, side(8)?))
        .flatten()
}

fn vp8l_size(data: &[u8]) -> Option<ImageSize> {
    let bits = le32(data, 1)?;
    (data.first() == Some(&0x2f) && bits >> 29 == 0)
        .then(|| ImageSize::new((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1))
        .flatten()
}

type IsoBox<'a> = ([u8; 4], &'a [u8]);

fn iso_boxes(mut bytes: &[u8]) -> Option<Vec<IsoBox<'_>>> {
    let mut boxes = Vec::new();
    while !bytes.is_empty() {
        let kind = array(bytes, 4)?;
        let (start, length) = match be32(bytes, 0)? {
            0 => (8, bytes.len()),
            1 => (
                16,
                usize::try_from(u64::from_be_bytes(array(bytes, 8)?)).ok()?,
            ),
            length => (8, index(length)?),
        };
        let (inside, rest) = bytes.split_at_checked(length)?;
        boxes.push((kind, inside.get(start..)?));
        bytes = rest;
    }
    Some(boxes)
}

fn only<'a>(boxes: &[IsoBox<'a>], kind: [u8; 4]) -> Option<&'a [u8]> {
    let mut found = boxes.iter().filter(|found| found.0 == kind);
    let first = found.next()?;
    found.next().is_none().then_some(first.1)
}

fn avif_size(bytes: &[u8]) -> Option<ImageSize> {
    let file = iso_boxes(bytes)?;
    let brands = only(&file, *b"ftyp")?;
    let branded = |brand: &[u8]| brands.as_chunks::<4>().0.iter().any(|found| found == brand);
    if !branded(b"avif") || branded(b"avis") || file.iter().any(|found| found.0 == *b"moov") {
        return None;
    }
    let _pixels = only(&file, *b"mdat")?;
    let meta = only(&file, *b"meta")?.get(4..)?;
    let derived = [&b"grid"[..], b"tmap", b"iovl", b"iden"];
    if derived
        .iter()
        .any(|kind| memmem::find(meta, kind).is_some())
    {
        return None;
    }
    let properties = iso_boxes(only(&iso_boxes(meta)?, *b"iprp")?)?;
    let shared = iso_boxes(only(&properties, *b"ipco")?)?;
    let plain = shared.iter().all(|(kind, data)| match kind {
        b"irot" | b"imir" | b"clap" => false,
        b"pasp" => data.get(..4) == data.get(4..),
        _ => true,
    });
    if !plain {
        return None;
    }
    let _codec = shared.iter().find(|found| found.0 == *b"av1C")?;
    let extents = only(&shared, *b"ispe")?;
    ImageSize::new(be32(extents, 4)?, be32(extents, 8)?)
}

fn bmp_size(bytes: &[u8]) -> Option<ImageSize> {
    let header = le32(bytes, 14)?;
    let (width, height, bits, packing) = match header {
        12 => (
            u32::from(le16(bytes, 18)?),
            u32::from(le16(bytes, 20)?),
            le16(bytes, 24)?,
            0,
        ),
        40 | 52 | 56 | 108 | 124 => {
            let height = i32::from_le_bytes(array(bytes, 22)?);
            let packing = le32(bytes, 30)?;
            if height < 0 && !matches!(packing, 0 | 3) {
                return None;
            }
            (
                le32(bytes, 18)?,
                height.unsigned_abs(),
                le16(bytes, 28)?,
                packing,
            )
        }
        _ => return None,
    };
    let known = match (bits, packing) {
        (1 | 4 | 8 | 24, 0) | (4, 2) | (8, 1) => true,
        (16 | 32, 0 | 3) => header != 12,
        _ => false,
    };
    let start = index(le32(bytes, 10)?)?;
    let size = ImageSize::new(width, height)?;
    let row = (u64::from(width) * u64::from(bits)).div_ceil(32) * 4;
    let stored = u64::try_from(bytes.get(start..)?.len()).ok()?;
    let complete = matches!(packing, 1 | 2) || stored >= row * u64::from(height);
    let clear = start >= 14 + index(header)?;
    (known && complete && clear).then_some(size)
}

fn svg_size(bytes: &[u8]) -> Option<ImageSize> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !text.trim_start_matches(XML_SPACE).starts_with('<') || text.len() > MAX_SVG_BYTES {
        return None;
    }
    if text.chars().any(|letter| !xml_character(letter)) {
        return None;
    }
    let mut reader = NsReader::from_str(text);
    let config = reader.config_mut();
    config.check_comments = true;
    config.allow_dangling_amp = false;
    config.allow_unmatched_ends = false;
    config.check_end_names = true;
    let mut document = SvgDocument {
        ascii: text.is_ascii(),
        ..SvgDocument::default()
    };
    loop {
        let start = reader.buffer_position() == 0;
        let event = reader.read_event().ok()?;
        if matches!(event, Event::Eof) {
            break;
        }
        document.take(&event, start, reader.resolver())?;
    }
    (document.depth == 0).then_some(document.size).flatten()
}

const XML_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

const fn xml_character(letter: char) -> bool {
    matches!(letter, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..)
}

fn xml_name(name: &str) -> bool {
    let begins = |letter: char| letter.is_ascii_alphabetic() || letter == '_' || !letter.is_ascii();
    name.split(':').count() <= 2
        && name.split(':').all(|part| {
            part.starts_with(begins)
                && part.chars().all(|letter| {
                    begins(letter) || letter.is_ascii_digit() || matches!(letter, '-' | '.')
                })
        })
}

#[derive(Debug, Default)]
struct SvgDocument {
    ascii: bool,
    typed: bool,
    depth: usize,
    size: Option<ImageSize>,
}

impl SvgDocument {
    fn take(&mut self, event: &Event<'_>, start: bool, names: &NamespaceResolver) -> Option<()> {
        match event {
            Event::Start(element) => {
                self.element(element, names)?;
                self.depth += 1;
                (self.depth <= MAX_SVG_DEPTH).then_some(())
            }
            Event::Empty(element) => self.element(element, names),
            Event::End(_) => {
                self.depth = self.depth.checked_sub(1)?;
                Some(())
            }
            Event::Text(text) => self.text(text),
            Event::CData(_) => (self.depth > 0).then_some(()),
            Event::GeneralRef(reference) => {
                let character = reference.resolve_char_ref().ok()?;
                let predefined = matches!(&**reference, "amp" | "lt" | "gt" | "quot" | "apos");
                (self.depth > 0 && (predefined || character.is_some_and(xml_character)))
                    .then_some(())
            }
            Event::Decl(declaration) => (start && self.declared(declaration)).then_some(()),
            Event::PI(instruction) => plain_instruction(instruction).then_some(()),
            Event::DocType(kind) => {
                let first = !std::mem::replace(&mut self.typed, true) && self.size.is_none();
                (first && plain_doctype(kind)).then_some(())
            }
            Event::Comment(_) | Event::Eof => Some(()),
        }
    }

    fn text(&self, text: &BytesText<'_>) -> Option<()> {
        let blank = text.chars().all(|letter| XML_SPACE.contains(&letter));
        (blank || self.depth > 0 && !text.contains("]]>")).then_some(())
    }

    fn declared(&self, declaration: &BytesDecl<'_>) -> bool {
        let content = BytesStart::from_content(&**declaration, 3);
        let mut order = 0;
        content.attributes().all(|attribute| {
            let Ok(attribute) = attribute else {
                return false;
            };
            let value = &*attribute.value;
            let (place, known) = match attribute.key.0 {
                "version" => (1, value == "1.0"),
                "encoding" => (2, self.readable(value)),
                "standalone" => (3, matches!(value, "yes" | "no")),
                _ => return false,
            };
            let ordered = place > order && (order > 0 || place == 1);
            order = place;
            known && ordered
        }) && order > 0
    }

    fn readable(&self, encoding: &str) -> bool {
        let same = |name: &&str| encoding.eq_ignore_ascii_case(name);
        same(&"utf-8") || self.ascii && ["us-ascii", "iso-8859-1", "windows-1252"].iter().any(same)
    }

    fn element(&mut self, element: &BytesStart<'_>, names: &NamespaceResolver) -> Option<()> {
        let (space, local) = names.resolve_element(element.name());
        if !xml_name(element.name().0) || matches!(space, ResolveResult::Unknown(_)) {
            return None;
        }
        if !element.attributes_raw().is_empty() && !spaced_attributes(element.attributes_raw()) {
            return None;
        }
        let drawn = space == ResolveResult::Bound(Namespace(SVG_NAMESPACE));
        let mut width = None;
        let mut height = None;
        let mut moves_side = false;
        let mut linked = false;
        let mut style = None;
        for attribute in element.attributes() {
            let attribute = attribute.ok()?;
            let name = attribute.key;
            let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
            let unbound =
                name.as_namespace_binding().is_some() && name.0 != "xmlns" && value.is_empty();
            let unknown = name.as_namespace_binding().is_none()
                && matches!(names.resolve_attribute(name).0, ResolveResult::Unknown(_));
            if !xml_name(name.0) || attribute.value.contains('<') || unbound || unknown {
                return None;
            }
            match name.0 {
                "width" => width = Some(pixels(&value)),
                "height" => height = Some(pixels(&value)),
                "style" => style = Some(value),
                "attributeName" => moves_side = matches!(value.trim(), "width" | "height"),
                _ if name.local_name().into_inner() == "href" => linked = true,
                _ => {}
            }
        }
        if self.depth == 0 {
            let (width, height) = (width.flatten(), height.flatten());
            let agreed = style.is_none_or(|style| agrees(&style, width, height));
            let whole = self.size.is_none() && drawn && local.into_inner() == "svg" && agreed;
            let size = whole.then(|| ImageSize::new(width?, height?)).flatten()?;
            self.size = Some(size);
        }
        let animates = drawn && moves_side && (self.depth == 1 || linked);
        (!animates).then_some(())
    }
}

fn plain_instruction(instruction: &BytesPI<'_>) -> bool {
    let target = instruction.target();
    xml_name(target) && !target.eq_ignore_ascii_case("xml") && target != "xml-stylesheet"
}

fn plain_doctype(kind: &BytesText<'_>) -> bool {
    let kind = kind.trim_matches(XML_SPACE);
    let (name, rest) = kind.split_once(XML_SPACE).unwrap_or((kind, ""));
    let rest = rest.trim_start_matches(XML_SPACE);
    let (literals, rest) = match (rest.strip_prefix("PUBLIC"), rest.strip_prefix("SYSTEM")) {
        (Some(rest), _) => (2, rest),
        (_, Some(rest)) => (1, rest),
        _ => (0, rest),
    };
    let ends = (0..literals).try_fold(rest, |rest, _| {
        let literal = rest.strip_prefix(XML_SPACE)?.trim_start_matches(XML_SPACE);
        let quote = literal
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))?;
        literal
            .strip_prefix(quote)?
            .split_once(quote)
            .map(|(_, rest)| rest)
    });
    xml_name(name) && ends.is_some_and(|rest| rest.trim_matches(XML_SPACE).is_empty())
}

fn spaced_attributes(raw: &str) -> bool {
    let mut quote = None;
    let mut closed = false;
    for letter in raw.chars() {
        if closed && !XML_SPACE.contains(&letter) {
            return false;
        }
        closed = false;
        match quote {
            Some(open) if open == letter => {
                quote = None;
                closed = true;
            }
            None if matches!(letter, '"' | '\'') => quote = Some(letter),
            _ => {}
        }
    }
    quote.is_none()
}

fn pixels(value: &str) -> Option<u32> {
    let value = value.trim_matches(XML_SPACE);
    let number = value
        .split_at_checked(value.len().saturating_sub(2))
        .filter(|(_, unit)| unit.eq_ignore_ascii_case("px"))
        .map_or(value, |(number, _)| number);
    let whole = match number.split_once('.') {
        Some((whole, zeros)) if !zeros.is_empty() && zeros.bytes().all(|digit| digit == b'0') => {
            whole
        }
        Some(_) => return None,
        None => number,
    };
    whole
        .bytes()
        .all(|digit| digit.is_ascii_digit())
        .then(|| whole.parse().ok())
        .flatten()
}

fn agrees(style: &str, width: Option<u32>, height: Option<u32>) -> bool {
    !style.contains('\\')
        && !style.contains("/*")
        && style.split(';').all(|declaration| {
            let (name, value) = declaration.split_once(':').unwrap_or((declaration, ""));
            match name.trim().to_ascii_lowercase().as_str() {
                "width" => pixels(value) == width,
                "height" => pixels(value) == height,
                _ => true,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> Option<ImageSize> {
        ImageSize::new(width, height)
    }

    fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&length, kind, data, &crc.sum().to_be_bytes()].concat()
    }

    fn png(extra: &[Vec<u8>], late: &[Vec<u8>]) -> Vec<u8> {
        let header = chunk(b"IHDR", &[0, 0, 0, 60, 0, 0, 0, 40, 8, 2, 0, 0, 0]);
        let pixels = chunk(b"IDAT", &[0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend(header);
        out.extend(extra.concat());
        out.extend(pixels);
        out.extend(late.concat());
        out.extend(chunk(b"IEND", b""));
        out
    }

    fn tiff(big: bool, first: &[(u16, u16, u32)], detail: &[(u16, u16, u32)]) -> Vec<u8> {
        let short = |value: u16| {
            if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let long = |value: u32| {
            if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mut far = Vec::new();
        let start = 8 + 2 + 12 * (first.len() + 1) + 4 + 2 + 12 * detail.len() + 4;
        let mut table = |entries: &[(u16, u16, u32)]| {
            let mut out = short(u16::try_from(entries.len()).unwrap()).to_vec();
            for &(tag, kind, value) in entries {
                out.extend([short(tag), short(kind)].concat());
                out.extend(long(1));
                if kind == 5 {
                    out.extend(long(u32::try_from(start + far.len()).unwrap()));
                    far.extend([long(value), long(1)].concat());
                } else if kind == 3 {
                    out.extend(short(u16::try_from(value).unwrap()));
                    out.extend([0, 0]);
                } else {
                    out.extend(long(value));
                }
            }
            out.extend([0; 4]);
            out
        };
        let at = u32::try_from(8 + 2 + 12 * (first.len() + 1) + 4).unwrap();
        let first = table(&[first, &[(0x8769, 4, at)]].concat());
        let detail = table(detail);
        let mark = if big { b"MM\0*" } else { b"II*\0" };
        [mark.as_slice(), &long(8), &first, &detail, &far].concat()
    }

    fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
        let length = u16::try_from(data.len() + 2).unwrap().to_be_bytes();
        [&[0xff, marker], length.as_slice(), data].concat()
    }

    fn jpeg(extra: &[Vec<u8>]) -> Vec<u8> {
        let frame = [8, 0, 40, 0, 60, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1];
        let scan = segment(0xda, &[3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
        let parts = [
            b"\xff\xd8".to_vec(),
            extra.concat(),
            segment(0xc0, &frame),
            scan,
        ];
        [parts.concat(), b"\x12\x34\xff\xd9".to_vec()].concat()
    }

    fn turned_jpeg(tiff: &[u8]) -> Vec<u8> {
        jpeg(&[segment(0xe1, &[b"Exif\0\0", tiff].concat())])
    }

    #[test]
    fn reads_png() {
        assert_eq!(image_size(&png(&[], &[])), size(60, 40));
        for orientation in 0..=9 {
            let turned = (5..=8).contains(&orientation);
            let data = tiff(orientation % 2 == 0, &[(0x112, 3, orientation)], &[]);
            let expected = if turned { size(40, 60) } else { size(60, 40) };
            assert_eq!(image_size(&png(&[chunk(b"eXIf", &data)], &[])), expected);
            let late = image_size(&png(&[], &[chunk(b"eXIf", &data)]));
            assert_eq!(late, if turned { None } else { size(60, 40) });
        }
    }

    #[test]
    fn refuses_png_chrome_cannot_show() {
        assert_eq!(image_size(&png(&[chunk(b"ABCD", b"")], &[])), None);
        let mut broken = png(&[], &[]);
        broken[18] = 1;
        assert_eq!(image_size(&broken), None);
        assert_eq!(image_size(&png(&[], &[])[..40]), None);
    }

    #[test]
    fn reads_every_jpeg_orientation() {
        assert_eq!(image_size(&jpeg(&[])), size(60, 40));
        for orientation in 0..=9 {
            for big in [true, false] {
                let file = turned_jpeg(&tiff(big, &[(0x112, 3, orientation)], &[]));
                let turned = (5..=8).contains(&orientation);
                assert_eq!(
                    image_size(&file),
                    if turned { size(40, 60) } else { size(60, 40) }
                );
            }
        }
    }

    #[test]
    fn refuses_unclear_jpeg_metadata() {
        let six = tiff(false, &[(0x112, 3, 6)], &[]);
        assert_eq!(
            image_size(&turned_jpeg(&tiff(false, &[(0x112, 4, 6)], &[]))),
            None
        );
        assert_eq!(image_size(&turned_jpeg(&six[..20])), None);
        assert_eq!(
            image_size(&turned_jpeg(&tiff(false, &[], &[(0x112, 3, 6)]))),
            None
        );
        let twice = segment(0xe1, &[b"Exif\0\0", six.as_slice()].concat());
        assert_eq!(image_size(&jpeg(&[twice.clone(), twice])), None);
        assert_eq!(image_size(&jpeg(&[segment(0xc9, &[0; 15])])), None);
        for (marker, data) in [(0xc4, [0; 16]), (0xdb, [0; 16])] {
            assert_eq!(image_size(&jpeg(&[segment(marker, &data)])), None);
        }
        let file = jpeg(&[]);
        assert_eq!(image_size(&file[..file.len() - 2]), None);
    }

    #[test]
    fn applies_the_density_chrome_applies() {
        let dense = |orientation: u32, unit: u32, dots: u32, pixels: (u32, u32)| {
            let first = [
                (0x112, 3, orientation),
                (0x11a, 5, dots),
                (0x11b, 5, dots),
                (0x128, 3, unit),
            ];
            let detail = [(0xa002, 4, pixels.0), (0xa003, 4, pixels.1)];
            image_size(&turned_jpeg(&tiff(false, &first, &detail)))
        };
        assert_eq!(dense(1, 2, 144, (30, 20)), size(30, 20));
        assert_eq!(dense(6, 2, 144, (30, 20)), size(20, 30));
        assert_eq!(dense(1, 2, 36, (120, 80)), size(120, 80));
        assert_eq!(dense(1, 2, 72, (4000, 3000)), size(60, 40));
        assert_eq!(dense(1, 2, 300, (60, 40)), size(60, 40));
        assert_eq!(dense(1, 3, 144, (30, 20)), None);
        assert_eq!(dense(1, 2, 144, (31, 20)), None);
    }

    #[test]
    fn keeps_only_the_exif_that_matters() {
        let long = [
            b"II*\0\x08\0\0\0\x03\0".as_slice(),
            b"\x98\x82\x02\0\x05\0\0\0\x32\0\0\0",
        ];
        let rest = [
            b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0".as_slice(),
            b"\x0f\x01\x02\0\x02\0\0\0A\0\0\0",
        ];
        let data = [long.concat(), rest.concat(), b"\0\0\0\0Jane\0\0".to_vec()].concat();
        let kept = essential_exif(&data).unwrap();
        assert!(exif(&kept).unwrap().turns());
        assert!(memmem::find(&kept, b"Jane\0").is_some());
        assert_eq!(kept.len(), 8 + 2 + 24 + 4 + 6);
        assert_eq!(essential_exif(&kept).unwrap(), kept);
        assert_eq!(
            essential_exif(&tiff(true, &[(0x112, 3, 1)], &[])),
            Some(Vec::new())
        );
    }

    fn gif(screen: [u8; 4], frame: [u8; 8]) -> Vec<u8> {
        let header = [b"GIF89a".as_slice(), &screen, b"\x80\0\0\0\0\0\xff\xff\xff"].concat();
        let control = b"\x21\xf9\x04\0\0\0\0\0\x2c".to_vec();
        [
            header,
            control,
            frame.to_vec(),
            b"\0\x02\x02\x44\x01\0;".to_vec(),
        ]
        .concat()
    }

    #[test]
    fn reads_gif() {
        assert_eq!(
            image_size(&gif([60, 0, 40, 0], [0, 0, 0, 0, 60, 0, 40, 0])),
            size(60, 40)
        );
        assert_eq!(
            image_size(&gif([60, 0, 40, 0], [5, 0, 5, 0, 9, 0, 9, 0])),
            size(60, 40)
        );
        assert_eq!(
            image_size(&gif([60, 0, 40, 0], [5, 0, 5, 0, 60, 0, 40, 0])),
            None
        );
        assert_eq!(
            image_size(&gif([0, 0, 40, 0], [0, 0, 0, 0, 1, 0, 1, 0])),
            None
        );
    }

    fn webp(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (kind, data) in chunks {
            body.extend(*kind);
            body.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
            body.extend(*data);
            body.resize(body.len().next_multiple_of(2), 0);
        }
        let length = u32::try_from(body.len()).unwrap().to_le_bytes();
        [b"RIFF".as_slice(), &length, &body].concat()
    }

    #[test]
    fn reads_webp() {
        let lossy = b"\x10\0\0\x9d\x01\x2a\x3c\x40\x28\0";
        let lossless = b"\x2f\x3b\xc0\x09\0\0";
        let canvas = [0, 0, 0, 0, 59, 0, 0, 39, 0, 0];
        let moving = [2, 0, 0, 0, 59, 0, 0, 39, 0, 0];
        assert_eq!(image_size(&webp(&[(b"VP8 ", lossy)])), size(60, 40));
        assert_eq!(image_size(&webp(&[(b"VP8L", lossless)])), size(60, 40));
        assert_eq!(
            image_size(&webp(&[(b"VP8X", &canvas), (b"VP8 ", lossy)])),
            size(60, 40)
        );
        assert_eq!(
            image_size(&webp(&[(b"VP8X", &moving), (b"ANMF", b"")])),
            size(60, 40)
        );
        let wrong = [0, 0, 0, 0, 58, 0, 0, 39, 0, 0];
        assert_eq!(
            image_size(&webp(&[(b"VP8X", &wrong), (b"VP8 ", lossy)])),
            None
        );
        let [plain, turned] = [1, 6].map(|value| tiff(false, &[(0x112, 3, value)], &[]));
        let file = |exif: &[u8]| webp(&[(b"VP8X", &canvas), (b"VP8 ", lossy), (b"EXIF", exif)]);
        assert_eq!(image_size(&file(&plain)), size(60, 40));
        assert_eq!(image_size(&file(&turned)), None);
    }

    fn iso(kind: &[u8], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len() + 8).unwrap().to_be_bytes();
        [&length, kind, data].concat()
    }

    fn avif(extra: &[Vec<u8>]) -> Vec<u8> {
        let extents = iso(b"ispe", &[0, 0, 0, 0, 0, 0, 0, 60, 0, 0, 0, 40]);
        let shared = [extents, iso(b"av1C", &[0x81, 0, 0, 0]), extra.concat()].concat();
        let meta = [vec![0; 4], iso(b"iprp", &iso(b"ipco", &shared))].concat();
        let brand = iso(b"ftyp", b"avif\0\0\0\0avifmif1");
        [brand, iso(b"meta", &meta), iso(b"mdat", b"x")].concat()
    }

    #[test]
    fn reads_plain_avif_only() {
        assert_eq!(image_size(&avif(&[])), size(60, 40));
        assert_eq!(
            image_size(&avif(&[iso(b"pasp", &[0, 0, 0, 1, 0, 0, 0, 1])])),
            size(60, 40)
        );
        assert_eq!(
            image_size(&avif(&[iso(b"pasp", &[0, 0, 0, 2, 0, 0, 0, 1])])),
            None
        );
        for turn in [b"irot", b"imir", b"clap", b"ispe"] {
            assert_eq!(image_size(&avif(&[iso(turn, &[1])])), None);
        }
    }

    #[test]
    fn reads_bmp() {
        let bmp = |height: i32, bits: u16, packing: u32| {
            let head = [b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x02\0\0\0".as_slice()];
            let tail = [&height.to_le_bytes()[..], &[1, 0], &bits.to_le_bytes()].concat();
            [
                head.concat(),
                tail,
                packing.to_le_bytes().to_vec(),
                vec![0; 60],
            ]
            .concat()
        };
        assert_eq!(image_size(&bmp(3, 24, 0)), size(2, 3));
        assert_eq!(image_size(&bmp(-3, 24, 0)), size(2, 3));
        assert_eq!(image_size(&bmp(i32::MIN, 24, 0)), None);
        assert_eq!(image_size(&bmp(3, 24, 1)), None);
        assert_eq!(image_size(&bmp(30, 24, 0)), None);
    }

    fn svg(before: &str, attributes: &str, inside: &str) -> Option<ImageSize> {
        let space = "http://www.w3.org/2000/svg";
        image_size(format!("{before}<svg xmlns=\"{space}\" {attributes}>{inside}</svg>").as_bytes())
    }

    #[test]
    fn reads_absolute_svg() {
        let sides = r#"width="60" height="40px""#;
        assert_eq!(svg("", sides, "<g><path d=\"M0 0\"/></g>"), size(60, 40));
        assert_eq!(svg("", r#"width="60.0" height=" 40PX ""#, ""), size(60, 40));
        assert_eq!(
            svg(
                "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                sides,
                ""
            ),
            size(60, 40)
        );
        assert_eq!(
            svg("<!DOCTYPE svg PUBLIC \"a\" 'b'>", sides, "&#38;&amp;"),
            size(60, 40)
        );
        assert_eq!(
            svg(
                "",
                &format!("{sides} style=\"width:60px;max-width:9px\""),
                ""
            ),
            size(60, 40)
        );
        let named = b"<s:svg xmlns:s='http://www.w3.org/2000/svg' width='6' height='4'/>";
        assert_eq!(image_size(named), size(6, 4));
    }

    #[test]
    fn refuses_other_svg() {
        for sides in [
            "",
            r#"width="60""#,
            r#"width="60" height="100%""#,
            r#"width="60pt" height="40pt""#,
            r#"width="60.5" height="40""#,
            r#"width="0" height="40""#,
            r#"width="6e1" height="40""#,
            r#"width="60" height="40" style="WIDTH:9px""#,
            r#"width="60" height="40" width="60""#,
            r#"width="60"height="40""#,
            r#"width="60" height="40" x:y="""#,
        ] {
            assert_eq!(svg("", sides, ""), None, "{sides}");
        }
        for inside in [
            "<set attributeName='width' to='9'/>",
            "<g><set href='#a' attributeName='height' to='9'/></g>",
            "&nbsp;",
            "a & b",
            "<g>",
            "<g></a>",
            "<g a='<'/>",
            "<a:b/>",
            "<!-- a -- b -->",
            "]]>",
            "\u{1}",
        ] {
            assert_eq!(
                svg("", r#"width="60" height="40""#, inside),
                None,
                "{inside}"
            );
        }
        for before in [
            "x",
            " <?xml version=\"1.0\"?>",
            "<?xml version=\"1.0\" encoding=\"utf-16\"?>",
        ] {
            assert_eq!(
                svg(before, r#"width="60" height="40""#, ""),
                None,
                "{before}"
            );
        }
        assert_eq!(image_size(br#"<svg width="60" height="40"/>"#), None);
        assert_eq!(
            image_size(b"<html><svg width='6' height='4'/></html>"),
            None
        );
    }

    #[test]
    fn survives_damaged_files() {
        let turned = turned_jpeg(&tiff(
            true,
            &[(0x112, 3, 6), (0x11a, 5, 72)],
            &[(0xa002, 4, 9)],
        ));
        let moving = [2, 0, 0, 0, 59, 0, 0, 39, 0, 0];
        let vector = "<svg xmlns='http://www.w3.org/2000/svg' width='6' height='4'>&amp;</svg>";
        let files = [
            png(&[chunk(b"eXIf", &tiff(false, &[(0x112, 3, 6)], &[]))], &[]),
            turned,
            gif([60, 0, 40, 0], [0, 0, 0, 0, 60, 0, 40, 0]),
            webp(&[
                (b"VP8X", &moving),
                (b"ANMF", b""),
                (b"EXIF", b"II*\0\x08\0\0\0"),
            ]),
            avif(&[]),
            vector.as_bytes().to_vec(),
        ];
        for file in &files {
            for at in 0..file.len() {
                let _cut = image_size(&file[..at]);
                for value in [0, 1, 0x7f, 0x80, 0xff] {
                    let mut damaged = file.clone();
                    damaged[at] = value;
                    let _changed = image_size(&damaged);
                }
            }
        }
    }
}
