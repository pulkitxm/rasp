/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

const BROKEN: &str = "unable to unescape string";
const INVALID: &str = "invalid unicode code point";

fn strip<'a>(text: &'a str, quote: &str) -> Option<&'a str> {
    text.strip_prefix(quote)?.strip_suffix(quote)
}

fn body(text: &str) -> Option<&str> {
    let long = text.len() >= 6;
    for (triple, single) in [("'''", "'"), ("\"\"\"", "\"")] {
        if long && text.starts_with(triple) {
            return strip(text, triple);
        }
        if text.starts_with(single) {
            return strip(text, single).filter(|_| text.len() >= 2);
        }
    }
    None
}

fn number(digits: &str, base: u32) -> Option<u32> {
    u32::from_str_radix(digits, base).ok()
}

pub(super) fn unescape(text: &str, bytes: bool) -> Result<Vec<u8>, &'static str> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let raw = text.strip_prefix(['r', 'R']);
    let inner = body(raw.unwrap_or(&text)).ok_or(BROKEN)?;
    if raw.is_some() {
        return Ok(inner.as_bytes().to_vec());
    }
    let mut out = Vec::with_capacity(inner.len());
    let mut rest = inner;
    while let Some(at) = rest.find('\\') {
        let (before, after) = rest.split_at(at);
        out.extend_from_slice(before.as_bytes());
        rest = escape(
            after.strip_prefix('\\').unwrap_or_default(),
            bytes,
            &mut out,
        )?;
    }
    out.extend_from_slice(rest.as_bytes());
    Ok(out)
}

fn escape<'a>(text: &'a str, bytes: bool, out: &mut Vec<u8>) -> Result<&'a str, &'static str> {
    let kind = text.chars().next().ok_or(BROKEN)?;
    let rest = text.strip_prefix(kind).unwrap_or_default();
    let simple = match kind {
        'a' => Some(7),
        'b' => Some(8),
        'f' => Some(12),
        'n' => Some(10),
        'r' => Some(13),
        't' => Some(9),
        'v' => Some(11),
        '\\' => Some(b'\\'),
        '\'' => Some(b'\''),
        '"' => Some(b'"'),
        '`' => Some(b'`'),
        '?' => Some(b'?'),
        _ => None,
    };
    if let Some(byte) = simple {
        out.push(byte);
        return Ok(rest);
    }
    let (from, size, base) = match kind {
        'x' | 'X' => (rest, 2, 16),
        'u' if !bytes => (rest, 4, 16),
        'U' if !bytes => (rest, 8, 16),
        '0'..='3' => (text, 3, 8),
        _ => return Err(BROKEN),
    };
    let (digits, rest) = from.split_at_checked(size).ok_or(BROKEN)?;
    let value = number(digits, base).ok_or(BROKEN)?;
    if bytes {
        out.push(u8::try_from(value).map_err(|_| INVALID)?);
    } else {
        let found = char::from_u32(value).ok_or(INVALID)?;
        out.extend_from_slice(found.encode_utf8(&mut [0; 4]).as_bytes());
    }
    Ok(rest)
}
