/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use std::borrow::Cow;

pub(super) fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains(['\\', '&']) {
        return text.into();
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '&']) {
        output.push_str(&rest[..at]);
        rest = &rest[at..];
        let consumed = if let Some(escaped) = rest.strip_prefix('\\') {
            escaped
                .bytes()
                .next()
                .filter(u8::is_ascii_punctuation)
                .map(|byte| {
                    output.push(char::from(byte));
                    2
                })
        } else {
            entity_end(rest).inspect(|&end| push_entity(&mut output, &rest[..end]))
        };
        let consumed = consumed.unwrap_or_else(|| {
            output.push_str(&rest[..1]);
            1
        });
        rest = &rest[consumed..];
    }
    output.push_str(rest);
    output.into()
}

fn entity_end(text: &str) -> Option<usize> {
    let end = text.find(';')?;
    let name = &text.as_bytes()[1..end];
    let valid = match name {
        [b'#', b'x' | b'X', digits @ ..] => {
            matches!(digits.len(), 1..=6) && digits.iter().all(u8::is_ascii_hexdigit)
        }
        [b'#', digits @ ..] => {
            matches!(digits.len(), 1..=7) && digits.iter().all(u8::is_ascii_digit)
        }
        [first, rest @ ..] => {
            first.is_ascii_alphabetic()
                && matches!(rest.len(), 1..=31)
                && rest.iter().all(u8::is_ascii_alphanumeric)
        }
        [] => false,
    };
    valid.then_some(end + 1)
}

fn push_entity(output: &mut String, entity: &str) {
    const ENTITIES: &str = include_str!("entities.txt");
    let name = &entity[1..entity.len() - 1];
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        output.push(match code {
            Ok(0) | Err(_) => char::REPLACEMENT_CHARACTER,
            Ok(0xD800..=0xDFFF) => '?',
            Ok(code) => char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER),
        });
        return;
    }
    let code_points = ENTITIES
        .lines()
        .filter_map(|line| line.split_once('='))
        .find_map(|(known, value)| (known == name).then_some(value));
    match code_points {
        Some(code_points) => output.extend(
            code_points
                .split(' ')
                .filter_map(|code| u32::from_str_radix(code, 16).ok())
                .filter_map(char::from_u32),
        ),
        None => output.push_str(entity),
    }
}
