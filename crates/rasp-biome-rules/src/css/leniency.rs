use std::ops::Range;

use biome_css_parser::CssParse;

pub(crate) fn parse_again(text: &str, parse: impl Fn(&str) -> CssParse) -> Option<CssParse> {
    let declarations = Declarations::of(text);
    let mut readable = text.as_bytes().to_vec();
    for mark in declarations.comment_marks {
        readable.get_mut(mark)?.fill(b' ');
    }
    for star in declarations.stars {
        *readable.get_mut(star)? = b'_';
    }
    if text.trim_end().ends_with(['"', '\'', ')']) {
        readable.push(b';');
    }
    let parsed = parse(std::str::from_utf8(&readable).ok()?);
    if !parsed.has_errors() {
        return Some(parsed);
    }
    let mut errors: Vec<usize> = parsed
        .diagnostics()
        .iter()
        .filter_map(|error| Some(u32::from(error.span()?.start()) as usize))
        .collect();
    errors.sort_unstable();
    let mut is_changed = false;
    for value in declarations.free_values {
        let before = errors.partition_point(|at| *at < value.start);
        if errors.get(before).is_none_or(|at| *at > value.end) {
            continue;
        }
        let (first, rest) = readable.get_mut(value)?.split_first_mut()?;
        *first = b'_';
        for byte in rest {
            if !matches!(byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
        is_changed = true;
    }
    if !is_changed {
        return None;
    }
    let parsed = parse(std::str::from_utf8(&readable).ok()?);
    (!parsed.has_errors()).then_some(parsed)
}

#[derive(Default)]
struct Declarations {
    comment_marks: Vec<Range<usize>>,
    stars: Vec<usize>,
    free_values: Vec<Range<usize>>,
}

impl Declarations {
    fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut found = Self::default();
        let mut at = 0;
        let mut is_start = true;
        while let Some(byte) = bytes.get(at) {
            match byte {
                b'{' | b'}' | b';' => {
                    is_start = true;
                    at += 1;
                }
                _ if byte.is_ascii_whitespace() => at += 1,
                b'/' if bytes.get(at + 1) == Some(&b'*') => at = after(bytes, at),
                _ if is_start && comment_mark(bytes, at).is_some() => {
                    let end = at + comment_mark(bytes, at).unwrap_or_default();
                    found.comment_marks.push(at..end);
                    at = end;
                }
                _ if is_start => {
                    is_start = false;
                    at = found.read(bytes, at);
                }
                _ => at = after(bytes, at),
            }
        }
        found
    }

    fn read(&mut self, bytes: &[u8], start: usize) -> usize {
        let is_star = bytes.get(start) == Some(&b'*');
        let name_start = start + usize::from(is_star);
        let is_letter = |at: usize| matches!(bytes.get(at), Some(byte) if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | 128..));
        let name_end = (name_start..)
            .find(|at| !is_letter(*at))
            .unwrap_or(name_start);
        let colon = (name_end..)
            .find(|at| !matches!(bytes.get(*at), Some(byte) if byte.is_ascii_whitespace()))
            .unwrap_or(name_end);
        if name_start == name_end || bytes.get(colon) != Some(&b':') {
            return after(bytes, start);
        }
        let value_start = (colon + 1..)
            .find(|at| !matches!(bytes.get(*at), Some(byte) if byte.is_ascii_whitespace()))
            .unwrap_or(colon + 1);
        let end = end_of_value(bytes, value_start);
        if bytes.get(end) == Some(&b'{') {
            return value_start;
        }
        if is_star {
            self.stars.push(start);
        }
        let name = bytes.get(name_start..name_end).unwrap_or_default();
        let is_free = name.starts_with(b"--")
            || [b"filter".as_slice(), b"-ms-filter", b"behavior"]
                .iter()
                .any(|free| name.eq_ignore_ascii_case(free));
        if is_free && value_start < end {
            self.free_values.push(value_start..end);
        }
        end
    }
}

fn comment_mark(bytes: &[u8], at: usize) -> Option<usize> {
    let rest = bytes.get(at..)?;
    let marks: [&[u8]; 2] = [b"<!--", b"-->"];
    marks
        .iter()
        .find(|mark| rest.starts_with(mark))
        .map(|mark| mark.len())
}

fn end_of_value(bytes: &[u8], start: usize) -> usize {
    let mut depth = 0_usize;
    let mut at = start;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b';' | b'}' | b'{' if depth == 0 => return at,
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        at = after(bytes, at);
    }
    bytes.len()
}

fn after(bytes: &[u8], at: usize) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    match rest {
        [b'/', b'*', ..] => rest
            .windows(2)
            .skip(2)
            .position(|pair| pair == b"*/")
            .map_or(bytes.len(), |end| at + end + 4),
        [b'\\', _, ..] => at + 2,
        [quote @ (b'"' | b'\''), inner @ ..] => {
            let mut is_escaped = false;
            let end = inner.iter().position(|byte| {
                let is_end = !is_escaped && (byte == quote || *byte == b'\n');
                is_escaped = !is_escaped && *byte == b'\\';
                is_end
            });
            end.map_or(bytes.len(), |end| at + end + 2)
        }
        _ => at + 1,
    }
}
