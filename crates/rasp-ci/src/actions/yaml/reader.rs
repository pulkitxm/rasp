const CHUNK: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf16 { little: bool },
}

#[derive(Debug)]
pub(super) struct Reader<'a> {
    raw: &'a [u8],
    encoding: Encoding,
    taken: usize,
    chunk_end: usize,
    chars: Vec<char>,
    pub(super) fault: Option<&'static str>,
}

const fn is_allowed(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{85}')
        || (c >= ' ' && c <= '~')
        || (c >= '\u{a0}' && c <= '\u{fffd}')
        || c >= '\u{10000}'
}

impl<'a> Reader<'a> {
    pub(super) fn new(raw: &'a [u8]) -> Self {
        let (encoding, taken) = if raw.starts_with(b"\xff\xfe") {
            (Encoding::Utf16 { little: true }, 2)
        } else if raw.starts_with(b"\xfe\xff") {
            (Encoding::Utf16 { little: false }, 2)
        } else if raw.starts_with(b"\xef\xbb\xbf") {
            (Encoding::Utf8, 3)
        } else {
            (Encoding::Utf8, 0)
        };
        Self {
            raw,
            encoding,
            taken,
            chunk_end: CHUNK.min(raw.len()),
            chars: Vec::new(),
            fault: None,
        }
    }

    pub(super) fn at(&mut self, index: usize) -> char {
        while index >= self.chars.len() && self.fault.is_none() && self.taken < self.raw.len() {
            self.fault = self.decode_chunk().err();
            self.chunk_end = (self.taken + CHUNK).min(self.raw.len());
        }
        self.chars.get(index).copied().unwrap_or('\0')
    }

    fn decode_chunk(&mut self) -> Result<(), &'static str> {
        while self.taken < self.chunk_end {
            let rest = self.raw.get(self.taken..self.chunk_end).unwrap_or_default();
            let decoded = match self.encoding {
                Encoding::Utf8 => decode_utf8(rest)?,
                Encoding::Utf16 { little } => decode_utf16(rest, little)?,
            };
            match decoded {
                Some((c, width)) if is_allowed(c) => {
                    self.taken += width;
                    self.chars.push(c);
                }
                Some(_) => return Err("control characters are not allowed"),
                None if self.chunk_end < self.raw.len() => return Ok(()),
                None if self.encoding == Encoding::Utf8 => {
                    return Err("incomplete UTF-8 octet sequence");
                }
                None if rest.len() < 2 => return Err("incomplete UTF-16 character"),
                None => return Err("incomplete UTF-16 surrogate pair"),
            }
        }
        Ok(())
    }
}

fn decode_utf8(bytes: &[u8]) -> Result<Option<(char, usize)>, &'static str> {
    let Some(first) = bytes.first().copied() else {
        return Ok(None);
    };
    let (width, bits, least) = match first {
        0..=0x7f => (1, first, 0),
        0xc0..=0xdf => (2, first & 0x1f, 0x80),
        0xe0..=0xef => (3, first & 0x0f, 0x800),
        0xf0..=0xf7 => (4, first & 0x07, 0x1_0000),
        _ => return Err("invalid leading UTF-8 octet"),
    };
    let Some(rest) = bytes.get(1..width) else {
        return Ok(None);
    };
    let mut value = u32::from(bits);
    for octet in rest {
        if octet & 0xc0 != 0x80 {
            return Err("invalid trailing UTF-8 octet");
        }
        value = (value << 6) + u32::from(octet & 0x3f);
    }
    if value < least {
        return Err("invalid length of a UTF-8 sequence");
    }
    char::from_u32(value)
        .map(|c| Some((c, width)))
        .ok_or("invalid Unicode character")
}

fn decode_utf16(bytes: &[u8], little: bool) -> Result<Option<(char, usize)>, &'static str> {
    let unit = |at: usize| {
        let pair = [*bytes.get(at)?, *bytes.get(at + 1)?];
        Some(if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    };
    let Some(first) = unit(0) else {
        return Ok(None);
    };
    if let Some(c) = char::from_u32(u32::from(first)) {
        return Ok(Some((c, 2)));
    }
    if first >= 0xdc00 {
        return Err("unexpected low surrogate area");
    }
    let Some(second) = unit(2) else {
        return Ok(None);
    };
    char::decode_utf16([first, second])
        .next()
        .and_then(Result::ok)
        .map(|c| Some((c, 4)))
        .ok_or("expected low surrogate area")
}
