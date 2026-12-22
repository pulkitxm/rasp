/*!
Derived from protovalidate-go, changed and rewritten in Rust.
Copyright 2023-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::{Cursor, is_ip};

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'='
    )
}

fn is_plain(byte: u8) -> bool {
    is_unreserved(byte) || is_delimiter(byte)
}

fn is_path(byte: u8) -> bool {
    is_plain(byte) || matches!(byte, b':' | b'@')
}

fn is_query(byte: u8) -> bool {
    is_path(byte) || matches!(byte, b'/' | b'?')
}

fn encoded(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.at;
    let hex = |byte: u8| byte.is_ascii_hexdigit();
    let found = cursor.take(b'%') && cursor.accept(hex) && cursor.accept(hex);
    if !found {
        cursor.at = start;
    }
    found
}

fn skip(cursor: &mut Cursor<'_>, wanted: fn(u8) -> bool) -> usize {
    let start = cursor.at;
    while cursor.accept(wanted) || encoded(cursor) {}
    cursor.at - start
}

type Part = fn(&mut Cursor<'_>) -> bool;

fn attempt(cursor: &mut Cursor<'_>, part: Part) -> bool {
    let start = cursor.at;
    let found = part(cursor);
    if !found {
        cursor.at = start;
    }
    found
}

fn is_authority_end(cursor: &Cursor<'_>) -> bool {
    matches!(cursor.peek(), None | Some(b'?' | b'#' | b'/'))
}

fn is_path_end(cursor: &Cursor<'_>) -> bool {
    matches!(cursor.peek(), None | Some(b'?' | b'#'))
}

fn scheme(cursor: &mut Cursor<'_>) -> bool {
    let is_part = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.');
    cursor.accept(|byte| byte.is_ascii_alphabetic()) && {
        cursor.skip(is_part);
        cursor.take(b':')
    }
}

fn user(cursor: &mut Cursor<'_>) -> bool {
    skip(cursor, |byte| is_plain(byte) || byte == b':');
    cursor.take(b'@')
}

fn six(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.at;
    cursor.skip(|byte| byte == b':' || byte.is_ascii_hexdigit());
    is_ip(cursor.since(start), 6)
}

fn six_with_zone(cursor: &mut Cursor<'_>) -> bool {
    six(cursor)
        && cursor.take(b'%')
        && cursor.take(b'2')
        && cursor.take(b'5')
        && skip(cursor, is_unreserved) > 0
}

fn future(cursor: &mut Cursor<'_>) -> bool {
    cursor.take(b'v')
        && cursor.skip(|byte| byte.is_ascii_hexdigit()) > 0
        && cursor.take(b'.')
        && cursor.skip(|byte| is_plain(byte) || byte == b':') > 0
}

fn literal(cursor: &mut Cursor<'_>) -> bool {
    if !cursor.take(b'[') {
        return false;
    }
    [
        (|cursor| six(cursor) && cursor.take(b']')) as Part,
        |cursor| six_with_zone(cursor) && cursor.take(b']'),
        |cursor| future(cursor) && cursor.take(b']'),
    ]
    .into_iter()
    .any(|part| attempt(cursor, part))
}

fn registered(cursor: &mut Cursor<'_>) -> bool {
    skip(cursor, is_plain);
    is_authority_end(cursor) || cursor.peek() == Some(b':')
}

fn is_decoded(text: &str) -> bool {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        bytes.extend_from_slice(before.as_bytes());
        let Some((digits, after)) = after.split_at_checked(2) else {
            return false;
        };
        bytes.push(u8::from_str_radix(digits, 16).unwrap_or_default());
        rest = after;
    }
    bytes.extend_from_slice(rest.as_bytes());
    std::str::from_utf8(&bytes).is_ok()
}

fn host(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.at;
    (attempt(cursor, literal) || attempt(cursor, registered)) && is_decoded(cursor.since(start))
}

fn authority(cursor: &mut Cursor<'_>) -> bool {
    attempt(cursor, user);
    if !host(cursor) {
        return false;
    }
    if cursor.take(b':') {
        cursor.skip(|byte| byte.is_ascii_digit());
    }
    is_authority_end(cursor)
}

fn segments(cursor: &mut Cursor<'_>) -> bool {
    while cursor.take(b'/') {
        skip(cursor, is_path);
    }
    is_path_end(cursor)
}

fn network(cursor: &mut Cursor<'_>) -> bool {
    cursor.take(b'/') && cursor.take(b'/') && authority(cursor) && segments(cursor)
}

fn absolute(cursor: &mut Cursor<'_>) -> bool {
    if !cursor.take(b'/') {
        return false;
    }
    if skip(cursor, is_path) > 0 {
        segments(cursor);
    }
    is_path_end(cursor)
}

fn rootless(cursor: &mut Cursor<'_>) -> bool {
    skip(cursor, is_path) > 0 && segments(cursor)
}

fn without_scheme(cursor: &mut Cursor<'_>) -> bool {
    skip(cursor, |byte| is_plain(byte) || byte == b'@') > 0 && segments(cursor)
}

fn path(cursor: &mut Cursor<'_>, relative: Part) -> bool {
    attempt(cursor, network)
        || attempt(cursor, absolute)
        || attempt(cursor, relative)
        || is_path_end(cursor)
}

fn tail(cursor: &mut Cursor<'_>) -> Option<bool> {
    for (mark, end) in [(b'?', Some(b'#')), (b'#', None)] {
        if !cursor.take(mark) {
            continue;
        }
        let start = cursor.at;
        skip(cursor, is_query);
        if !cursor.is_done() && (end.is_none() || cursor.peek() != end) {
            cursor.at = start;
            return None;
        }
    }
    Some(cursor.is_done())
}

fn uri(cursor: &mut Cursor<'_>) -> bool {
    let start = cursor.at;
    if !(scheme(cursor) && path(cursor, rootless)) {
        cursor.at = start;
        return false;
    }
    match tail(cursor) {
        Some(true) => true,
        Some(false) => {
            cursor.at = start;
            false
        }
        None => false,
    }
}

pub(in super::super) fn is_uri(text: &str) -> bool {
    uri(&mut Cursor::new(text))
}

pub(in super::super) fn is_uri_ref(text: &str) -> bool {
    let mut cursor = Cursor::new(text);
    uri(&mut cursor) || (path(&mut cursor, without_scheme) && tail(&mut cursor) == Some(true))
}
