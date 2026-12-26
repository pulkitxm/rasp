#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mode {
    pub(crate) interpolate: bool,
    pub(crate) regexp: bool,
    pub(crate) squiggly: bool,
    pub(crate) words: bool,
    pub(crate) open: u8,
    pub(crate) close: u8,
    pub(crate) version: u16,
}

pub(crate) const HEREDOC_DELIMITER: u8 = 0;

impl Mode {
    pub(crate) fn from_opening(opening: &str, version: u16) -> Self {
        let bytes = opening.as_bytes();
        let last = bytes.last().copied().unwrap_or(b'"');
        if opening.starts_with("<<") {
            return Self {
                interpolate: last != b'\'',
                regexp: false,
                squiggly: opening.starts_with("<<~"),
                words: false,
                open: HEREDOC_DELIMITER,
                close: HEREDOC_DELIMITER,
                version,
            };
        }
        let interpolate = !matches!(
            bytes,
            [b'\''] | [b':', b'\''] | [b'%', b'q' | b'w' | b'i' | b's', _]
        );
        let close = match last {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b'<' => b'>',
            other => other,
        };
        Self {
            interpolate,
            regexp: last == b'/' && bytes.len() == 1 || opening.starts_with("%r"),
            squiggly: false,
            words: matches!(bytes, [b'%', b'w' | b'W' | b'i' | b'I', ..]),
            open: last,
            close,
            version,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) begin: usize,
    pub(crate) end: usize,
    pub(crate) value: Vec<u8>,
}

pub(crate) const fn is_end_of_input(byte: u8) -> bool {
    matches!(byte, 0x00 | 0x04 | 0x1a)
}

pub(crate) fn pieces(text: &[u8], begin: usize, end: usize, mode: Mode) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut value = Vec::new();
    let mut start = begin;
    let mut at = begin;
    while at < end {
        let byte = text[at];
        if byte == b'\n' || mode.version < 33 && is_end_of_input(byte) {
            value.push(byte);
            at += 1;
            out.push(Piece {
                begin: start,
                end: at,
                value: std::mem::take(&mut value),
            });
            start = at;
        } else if byte == b'\\' && at + 1 < end {
            let flush = !mode.interpolate && text[at + 1] == b'\n';
            at = escape(text, at, end, mode, &mut value);
            if flush {
                out.push(Piece {
                    begin: start,
                    end: at,
                    value: std::mem::take(&mut value),
                });
                start = at;
            }
        } else {
            value.push(byte);
            at += 1;
        }
    }
    if start < end {
        out.push(Piece {
            begin: start,
            end,
            value,
        });
    }
    out
}

fn char_len(byte: u8) -> usize {
    match byte {
        0..=0xbf => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

fn escape(text: &[u8], at: usize, end: usize, mode: Mode, value: &mut Vec<u8>) -> usize {
    let next = text[at + 1];
    let width = char_len(next).min(end - at - 1);
    let after = at + 1 + width;
    let raw_heredoc = mode.version >= 33 && mode.close == HEREDOC_DELIMITER && !mode.interpolate;
    let munged = (next == b'\\' && !raw_heredoc)
        || (mode.close != HEREDOC_DELIMITER && (next == mode.open || next == mode.close));
    if munged {
        if mode.regexp && b"$()*+.<>?[\\]^{|}".contains(&next) {
            value.push(b'\\');
        }
        value.push(next);
        return after;
    }
    if next == b'\n' {
        if mode.squiggly || !mode.interpolate {
            value.extend_from_slice(b"\\\n");
        }
        return after;
    }
    let kept = mode.version < 31 || !matches!(next, b'c' | b'C' | b'M');
    if !mode.interpolate || (mode.regexp && kept) {
        value.extend_from_slice(&text[at..after]);
        return after;
    }
    if next == b'u' {
        return unicode(text, at, end, value);
    }
    let (byte, after) = byte_escape(text, at, end, mode.version < 33);
    match byte {
        Some(byte) if mode.regexp && mode.version >= 33 => {
            value.extend_from_slice(format!("\\x{byte:02X}").as_bytes());
        }
        Some(byte) => value.push(byte),
        None => value.extend_from_slice(&text[at + 1..after]),
    }
    after
}

fn unicode(text: &[u8], at: usize, end: usize, value: &mut Vec<u8>) -> usize {
    let mut push = |digits: &[u8]| {
        let digits = std::str::from_utf8(digits).unwrap_or_default();
        if let Some(ch) = u32::from_str_radix(digits, 16)
            .ok()
            .and_then(char::from_u32)
        {
            value.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        }
    };
    if text.get(at + 2) == Some(&b'{') {
        let close = text[at..end]
            .iter()
            .position(|&b| b == b'}')
            .map_or(end, |i| at + i);
        for digits in text[at + 3..close].split(u8::is_ascii_whitespace) {
            if !digits.is_empty() {
                push(digits);
            }
        }
        (close + 1).min(end)
    } else {
        let stop = (at + 6).min(end);
        push(&text[at + 2..stop]);
        stop
    }
}

fn byte_escape(text: &[u8], at: usize, end: usize, is_legacy: bool) -> (Option<u8>, usize) {
    let next = text[at + 1];
    let simple = |byte| (Some(byte), at + 2);
    match next {
        b'n' => simple(b'\n'),
        b't' => simple(b'\t'),
        b's' => simple(b' '),
        b'r' => simple(b'\r'),
        b'v' => simple(0x0b),
        b'f' => simple(0x0c),
        b'b' => simple(0x08),
        b'a' => simple(0x07),
        b'e' => simple(0x1b),
        b'0'..=b'7' => digits(text, at + 1, end, 3, 8),
        b'x' => digits(text, at + 2, end, 2, 16),
        b'c' => control(text, at + 2, end, is_legacy),
        b'C' if text.get(at + 2) == Some(&b'-') => control(text, at + 3, end, is_legacy),
        b'M' if text.get(at + 2) == Some(&b'-') => {
            let (byte, after) = plain_or_escape(text, at + 3, end, is_legacy);
            let mask = if is_legacy && text[at + 3..].starts_with(b"\\x") {
                0x9f
            } else {
                0xff
            };
            (byte.map(|b| b & mask | 0x80), after)
        }
        _ => (None, (at + 1 + char_len(next)).min(end)),
    }
}

fn control(text: &[u8], at: usize, end: usize, is_legacy: bool) -> (Option<u8>, usize) {
    if text.get(at) == Some(&b'?') {
        return (Some(0x7f), at + 1);
    }
    let (byte, after) = plain_or_escape(text, at, end, is_legacy);
    (byte.map(|b| b & 0x9f), after)
}

fn plain_or_escape(text: &[u8], at: usize, end: usize, is_legacy: bool) -> (Option<u8>, usize) {
    if at >= end {
        return (None, end);
    }
    if text[at] == b'\\' && at + 1 < end {
        if is_legacy && text[at + 1].is_ascii_digit() {
            return (Some(text[at + 1]), at + 2);
        }
        let (byte, after) = byte_escape(text, at, end, is_legacy);
        (byte.or_else(|| text.get(at + 1).copied()), after)
    } else {
        (Some(text[at]), at + 1)
    }
}

fn digits(text: &[u8], at: usize, end: usize, most: usize, radix: u32) -> (Option<u8>, usize) {
    let mut value = 0_u32;
    let mut stop = at;
    while stop < end && stop < at + most {
        let Some(digit) = (text[stop] as char).to_digit(radix) else {
            break;
        };
        value = value * radix + digit;
        stop += 1;
    }
    (Some((value & 0xff) as u8), stop)
}

const TAB_WIDTH: usize = 8;

pub(crate) fn width_after(start: usize, blanks: &[u8]) -> usize {
    blanks.iter().fold(start, |width, &byte| match byte {
        b'\t' => width + TAB_WIDTH - width % TAB_WIDTH,
        _ => width + 1,
    })
}

pub(crate) fn indent_of(line: &[u8]) -> Option<usize> {
    let mut level = 0;
    for &byte in line {
        match byte {
            b' ' => level += 1,
            b'\t' => level += TAB_WIDTH - level % TAB_WIDTH,
            b'\r' | b'\n' => return None,
            _ => return Some(level),
        }
    }
    None
}

#[derive(Debug)]
pub(crate) struct Dedenter {
    pub(crate) level: usize,
    pub(crate) at_line_begin: bool,
    pub(crate) like_ruby: bool,
}

impl Dedenter {
    pub(crate) fn dedent(&mut self, value: &[u8]) -> Vec<u8> {
        let mut lines: Vec<&[u8]> = Vec::new();
        let mut rest = value;
        while let Some(at) = rest.windows(2).position(|w| w == b"\\\n") {
            lines.push(&rest[..at]);
            rest = &rest[at + 2..];
        }
        if !rest.is_empty() || lines.is_empty() {
            lines.push(rest);
        }
        if lines.len() == 1 {
            lines[0] = value;
        }
        let mut out = Vec::with_capacity(value.len());
        for (index, line) in lines.iter().enumerate() {
            let remove = if index > 0 || self.at_line_begin {
                self.removable(line)
            } else {
                0
            };
            out.extend_from_slice(&line[remove..]);
        }
        self.at_line_begin = out.ends_with(b"\n");
        out
    }

    fn removed_by_ruby(&self, line: &[u8]) -> usize {
        let mut width = 0;
        line.iter()
            .take_while(|byte| {
                width = match byte {
                    b' ' => width + 1,
                    b'\t' => width + TAB_WIDTH - width % TAB_WIDTH,
                    _ => return false,
                };
                width <= self.level
            })
            .count()
    }

    fn removable(&self, line: &[u8]) -> usize {
        if self.like_ruby {
            return self.removed_by_ruby(line);
        }
        let mut left = self.level;
        let mut remove = 0;
        for &byte in line {
            if left == 0 {
                break;
            }
            match byte {
                b' ' => {
                    remove += 1;
                    left -= 1;
                }
                b'\t' => {
                    if TAB_WIDTH * (remove / TAB_WIDTH + 1) > self.level {
                        break;
                    }
                    remove += 1;
                    left = left.saturating_sub(TAB_WIDTH);
                }
                _ => break,
            }
        }
        remove
    }
}
