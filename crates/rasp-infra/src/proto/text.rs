/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::ops::Range;

pub(super) struct Escape {
    pub(super) length: usize,
    pub(super) valid: bool,
    pub(super) value: Value,
}

pub(super) enum Value {
    Byte(u8),
    Char(char),
    None,
}

pub(super) fn scan_escape(rest: &str) -> Escape {
    let Some(first) = rest.chars().next() else {
        return Escape {
            length: 0,
            valid: false,
            value: Value::None,
        };
    };
    let byte = |byte: u8| Escape {
        length: 1,
        valid: true,
        value: Value::Byte(byte),
    };
    match first {
        'n' => byte(b'\n'),
        'r' => byte(b'\r'),
        't' => byte(b'\t'),
        'a' => byte(7),
        'b' => byte(8),
        'f' => byte(12),
        'v' => byte(11),
        '\\' => byte(b'\\'),
        '\'' => byte(b'\''),
        '"' => byte(b'"'),
        '?' => byte(b'?'),
        '0'..='7' => octal(rest),
        'x' | 'X' => hexadecimal(rest, 2),
        'u' => hexadecimal(rest, 4),
        'U' => hexadecimal(rest, 8),
        _ => Escape {
            length: first.len_utf8(),
            valid: false,
            value: Value::None,
        },
    }
}

fn octal(rest: &str) -> Escape {
    let digits = rest
        .bytes()
        .take(3)
        .take_while(|b| matches!(b, b'0'..=b'7'));
    let (length, value) = digits.fold((0, 0_u8), |(length, value), digit| {
        let digit = digit.wrapping_sub(b'0');
        (length + 1, value.wrapping_mul(8).wrapping_add(digit))
    });
    Escape {
        length,
        valid: true,
        value: Value::Byte(value),
    }
}

fn hexadecimal(rest: &str, limit: usize) -> Escape {
    let (count, value) = rest
        .chars()
        .skip(1)
        .take(limit)
        .map_while(|c| c.to_digit(16))
        .fold((0, 0_u32), |(count, value), digit| {
            (count + 1, value.wrapping_mul(16).wrapping_add(digit))
        });
    let value = if limit == 2 {
        u8::try_from(value).map_or(Value::None, Value::Byte)
    } else {
        char::from_u32(value).map_or(Value::None, Value::Char)
    };
    let complete = count > 0 && (limit == 2 || count == limit);
    Escape {
        length: count + 1,
        valid: complete && !matches!(value, Value::None),
        value,
    }
}

#[must_use]
pub fn string_value(literal: &str) -> Vec<u8> {
    let start = literal.find(['"', '\'']).unwrap_or(0);
    let body = literal.get(start..).unwrap_or_default();
    let quote = if body.starts_with("\"\"\"") || body.starts_with("'''") {
        3
    } else {
        1
    };
    let quote = body.get(..quote).unwrap_or_default();
    let mut rest = body.strip_prefix(quote).unwrap_or_default();
    let mut value = Vec::with_capacity(rest.len());
    while !rest.is_empty() && !rest.starts_with(quote) {
        if let Some(escape) = rest.strip_prefix('\\') {
            let Escape {
                length, value: v, ..
            } = scan_escape(escape);
            match v {
                Value::Byte(byte) => value.push(byte),
                Value::Char(c) => value.extend_from_slice(c.to_string().as_bytes()),
                Value::None => {}
            }
            rest = escape.get(length..).unwrap_or_default();
        } else {
            let stops = |c: char| c == '\\' || quote.starts_with(c);
            let inner = usize::from(rest.starts_with(stops));
            let next = rest.get(inner..).and_then(|rest| rest.find(stops));
            let length = next.map_or(rest.len(), |next| inner + next);
            let (plain, tail) = rest.split_at_checked(length).unwrap_or((rest, ""));
            value.extend_from_slice(plain.as_bytes());
            rest = tail;
        }
    }
    value
}

pub(crate) fn escape_of(literal: &str, byte: u8) -> Option<Range<usize>> {
    let mut from = 0;
    loop {
        let rest = literal.get(from..)?;
        let start = from + rest.find('\\')?;
        let Escape { length, value, .. } = scan_escape(literal.get(start + 1..)?);
        let end = start + 1 + length;
        if matches!(value, Value::Byte(found) if found == byte) {
            return Some(start..end);
        }
        from = end;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::string_value;

    #[test]
    fn reads_the_value_of_every_kind_of_string() {
        for (literal, value) in [
            (r#""""#, ""),
            (r#""a\"b'c""#, "a\"b'c"),
            (r#"'a"b' "c""#, "a\"b"),
            (r#""""a"b""c\n""" d"#, "a\"b\"\"c\n"),
            (r#""\x41\101\u00e9é""#, "AA\u{e9}\u{e9}"),
            (r#""open"#, "open"),
        ] {
            assert_eq!(string_value(literal), value.as_bytes(), "{literal}");
        }
    }

    #[test]
    fn a_long_string_with_many_escapes_is_quick() {
        let start = Instant::now();
        for part in ["a\\n", "a\"", "é'"] {
            let text = part.repeat(300_000);
            assert_ne!(string_value(&format!("\"\"\"{text}\"\"\"")).len(), 0);
        }
        assert!(start.elapsed() < Duration::from_secs(60));
    }
}
