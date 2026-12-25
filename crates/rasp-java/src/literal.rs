use crate::text::{is_java_whitespace, lines};
use std::borrow::Cow;

pub const TEXT_BLOCK_DELIMITER: &str = "\"\"\"";

#[must_use]
pub fn string_value(source: &str) -> Cow<'_, str> {
    if !source.contains('\\') {
        return source.into();
    }
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(escape) = chars.next() else { break };
        match escape {
            'u' => {
                while chars.next_if_eq(&'u').is_some() {}
                let mut value = 0;
                for _ in 0..4 {
                    let Some(digit) = chars.next().and_then(|c| c.to_digit(16)) else {
                        break;
                    };
                    value = value * 16 + digit;
                }
                out.push(char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            '0'..='7' => {
                let mut value = escape.to_digit(8).unwrap_or(0);
                let limit = if escape <= '3' { 2 } else { 1 };
                for _ in 0..limit {
                    let Some(digit) = chars.next_if(|c| c.is_digit(8)) else {
                        break;
                    };
                    value = value * 8 + digit.to_digit(8).unwrap_or(0);
                }
                out.push(char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            's' => out.push(' '),
            '\n' => {}
            '\r' => {
                chars.next_if_eq(&'\n');
            }
            other => out.push(other),
        }
    }
    out.into()
}

#[must_use]
pub fn text_block_value(source: &str) -> String {
    string_value(&text_block_lines(source)).into_owned()
}

#[must_use]
pub fn text_block_lines(source: &str) -> String {
    let content: Vec<&str> = lines(source)
        .skip(1)
        .map(|line| line.trim_end_matches(['\n', '\r']))
        .collect();
    let mut stripped = strip_indent(&content);
    if let Some(last) = stripped.last_mut() {
        *last = last
            .strip_suffix(TEXT_BLOCK_DELIMITER)
            .unwrap_or(last)
            .trim_end_matches(is_java_whitespace);
    }
    stripped.join("\n")
}

#[must_use]
pub fn strip_indent<'t>(content: &[&'t str]) -> Vec<&'t str> {
    let indent = content
        .iter()
        .filter_map(|line| {
            let blank = line.chars().take_while(|c| is_java_whitespace(*c)).count();
            (blank < line.chars().count()).then_some(blank)
        })
        .min()
        .unwrap_or(0);
    content
        .iter()
        .map(|line| {
            let line = line.trim_end_matches(is_java_whitespace);
            line.char_indices()
                .nth(indent)
                .map_or("", |(at, _)| &line[at..])
        })
        .collect()
}
