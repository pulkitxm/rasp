/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use std::borrow::Cow;

pub(super) fn unescape(text: &str) -> Cow<'_, str> {
    if !text.contains(['\\', '&']) {
        return text.into();
    }
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((head, tail)) = rest
        .find(['\\', '&'])
        .and_then(|at| rest.split_at_checked(at))
    {
        output.push_str(head);
        rest = tail;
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
            entity_end(rest).inspect(|&end| {
                push_entity(&mut output, rest.get(..end).unwrap_or(rest));
            })
        };
        rest = if let Some((_, after)) =
            consumed.and_then(|consumed| rest.split_at_checked(consumed))
        {
            after
        } else {
            let mut chars = rest.chars();
            output.extend(chars.next());
            chars.as_str()
        };
    }
    output.push_str(rest);
    output.into()
}

fn entity_end(text: &str) -> Option<usize> {
    let end = text.find(';')?;
    let name = text.as_bytes().get(1..end)?;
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
    let name = entity
        .strip_prefix('&')
        .and_then(|name| name.strip_suffix(';'))
        .unwrap_or(entity);
    if let Some(number) = name.strip_prefix('#') {
        let code = number
            .strip_prefix(['x', 'X'])
            .map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16));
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
