/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::fmt::Write as _;
use std::sync::OnceLock;

use regex::Regex;

fn is_delimiter(c: char) -> bool {
    matches!(c, '.' | '-' | '_' | ' ' | '\t' | '\n' | '\r')
}

fn upper(c: char) -> char {
    let mut mapped = c.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(only), None) => only,
        _ => c,
    }
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

pub(super) fn pascal_case(name: &str) -> String {
    let mut output = String::with_capacity(name.len());
    let mut previous = None;
    for c in name.trim().chars() {
        if !is_delimiter(c) {
            let starts = previous.is_none_or(is_delimiter) || c.is_uppercase();
            output.push(if starts { upper(c) } else { lower(c) });
        }
        previous = Some(c);
    }
    output
}

fn snake_case(name: &str) -> String {
    let name = name.trim_matches(is_delimiter);
    let bytes = name.as_bytes();
    let byte = |at: Option<usize>| {
        at.and_then(|at| bytes.get(at))
            .map(|byte| char::from(*byte))
    };
    let mut output = String::with_capacity(name.len() + 4);
    for (at, c) in name.char_indices() {
        if at == 0 {
            output.push(c);
            continue;
        }
        let after_underscore = output.ends_with('_');
        if is_delimiter(c) {
            if !after_underscore {
                output.push('_');
            }
            continue;
        }
        let before_word = byte(Some(at + 1)).is_some_and(|next| {
            !next.is_uppercase() && !next.is_ascii_digit() && !is_delimiter(next)
        });
        let after_word = byte(at.checked_sub(1)).is_some_and(char::is_lowercase);
        if c.is_uppercase() && !after_underscore && (before_word || after_word) {
            output.push('_');
        }
        output.push(c);
    }
    output
}

pub(super) fn lower_snake_case(name: &str) -> String {
    snake_case(name).chars().map(lower).collect()
}

pub(super) fn upper_snake_case(name: &str) -> String {
    snake_case(name).chars().map(upper).collect()
}

fn is_printable(c: char) -> bool {
    static PRINTABLE: OnceLock<Option<Regex>> = OnceLock::new();
    let printable = PRINTABLE.get_or_init(|| Regex::new(r"^[\p{L}\p{M}\p{N}\p{P}\p{S} ]$").ok());
    let matches = |printable: &Regex| printable.is_match(c.encode_utf8(&mut [0; 4]));
    c.is_ascii() || printable.as_ref().is_none_or(matches)
}

pub(super) fn quote(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for c in text.chars() {
        match c {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{7}' => output.push_str("\\a"),
            '\u{8}' => output.push_str("\\b"),
            '\u{b}' => output.push_str("\\v"),
            '\u{c}' => output.push_str("\\f"),
            c if c.is_ascii_control() => {
                _ = write!(output, "\\x{:02x}", u32::from(c));
            }
            c if is_printable(c) => output.push(c),
            c if u32::from(c) <= 0xffff => {
                _ = write!(output, "\\u{:04x}", u32::from(c));
            }
            c => {
                _ = write!(output, "\\U{:08x}", u32::from(c));
            }
        }
    }
    output.push('"');
    output
}

pub(super) fn last_name(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(_, last)| last)
}

pub(super) fn scope_of(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(scope, _)| scope)
}

pub(super) fn append(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_owned()
    } else {
        format!("{scope}.{name}")
    }
}
