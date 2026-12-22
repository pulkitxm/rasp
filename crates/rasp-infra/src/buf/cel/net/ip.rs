/*!
Derived from protovalidate-go, changed and rewritten in Rust.
Copyright 2023-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::{Cursor, plain_number};

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

fn four(cursor: &mut Cursor<'_>) -> Option<u32> {
    let mut bits = 0;
    for index in 0..4 {
        if index > 0 && !cursor.take(b'.') {
            return None;
        }
        let start = cursor.at;
        cursor.skip(is_digit);
        bits = bits << 8 | plain_number(cursor.since(start), 255)?;
    }
    Some(bits)
}

fn prefix(cursor: &mut Cursor<'_>, high: u32) -> Option<u32> {
    if !cursor.take(b'/') {
        return None;
    }
    let start = cursor.at;
    cursor.skip(is_digit);
    plain_number(cursor.since(start), high).filter(|_| cursor.is_done())
}

fn exact_four(text: &str) -> Option<u32> {
    let mut cursor = Cursor::new(text);
    four(&mut cursor).filter(|_| cursor.is_done())
}

pub(super) fn is_four(text: &str) -> bool {
    exact_four(text).is_some()
}

pub(super) fn is_four_prefix(text: &str, strict: bool) -> bool {
    let mut cursor = Cursor::new(text);
    let found = four(&mut cursor).zip(prefix(&mut cursor, 32));
    found.is_some_and(|(bits, size)| {
        !strict || bits & u32::MAX.checked_shr(size).unwrap_or_default() == 0
    })
}

struct Six {
    bits: u128,
    zone: bool,
}

struct Pieces {
    before: Vec<u32>,
    after: Option<Vec<u32>>,
}

impl Pieces {
    fn count(&self) -> usize {
        self.before.len() + self.after.as_ref().map_or(0, Vec::len)
    }

    fn push(&mut self, piece: u32) {
        self.after.as_mut().unwrap_or(&mut self.before).push(piece);
    }

    fn bits(mut self) -> u128 {
        if let Some(after) = self.after.take() {
            let missing = 8_usize.saturating_sub(self.before.len() + after.len());
            self.before.extend(std::iter::repeat_n(0, missing));
            self.before.extend(after);
        }
        if self.before.len() != 8 {
            return 0;
        }
        let join = |bits, piece: &u32| bits << 16 | u128::from(*piece);
        self.before.iter().fold(0, join)
    }
}

struct NotFour;

fn dotted(cursor: &mut Cursor<'_>) -> Option<Result<u32, NotFour>> {
    let start = cursor.at;
    if cursor.skip(|byte| byte == b'.' || byte.is_ascii_digit()) >= 7 {
        return Some(exact_four(cursor.since(start)).ok_or(NotFour));
    }
    cursor.at = start;
    None
}

fn colons(cursor: &mut Cursor<'_>, pieces: &mut Pieces) -> bool {
    if cursor.take(b':') {
        let again = pieces.after.replace(Vec::new()).is_some();
        return !again && !cursor.take(b':');
    }
    cursor.at != 1 && !cursor.is_done()
}

fn six(cursor: &mut Cursor<'_>) -> Option<Six> {
    let mut pieces = Pieces {
        before: Vec::new(),
        after: None,
    };
    let mut zone = false;
    while !cursor.is_done() {
        let last = pieces.after.is_some() || pieces.count() == 6;
        if let Some(found) = last.then(|| dotted(cursor)).flatten() {
            let bits = found.ok()?;
            pieces.push(bits >> 16);
            pieces.push(bits & 0xffff);
            return Some(Six {
                bits: pieces.bits(),
                zone,
            });
        }
        let start = cursor.at;
        let size = cursor.skip(|byte| byte.is_ascii_hexdigit());
        if size > 4 {
            return None;
        }
        if size > 0 {
            pieces.push(u32::from_str_radix(cursor.since(start), 16).ok()?);
        } else if cursor.take(b':') {
            if !colons(cursor, &mut pieces) {
                return None;
            }
        } else if cursor.take(b'%') {
            if cursor.is_done() {
                return None;
            }
            cursor.at = cursor.text.len();
            zone = true;
        } else {
            break;
        }
    }
    let known = match pieces.after {
        Some(_) => pieces.count() < 8,
        None => pieces.count() == 8,
    };
    known.then(|| Six {
        bits: pieces.bits(),
        zone,
    })
}

pub(super) fn is_six(text: &str) -> bool {
    let mut cursor = Cursor::new(text);
    six(&mut cursor).is_some() && cursor.is_done()
}

pub(super) fn is_six_prefix(text: &str, strict: bool) -> bool {
    let mut cursor = Cursor::new(text);
    let found = six(&mut cursor)
        .filter(|found| !found.zone)
        .zip(prefix(&mut cursor, 128));
    found.is_some_and(|(found, size)| {
        !strict || found.bits & u128::MAX.checked_shr(size).unwrap_or_default() == 0
    })
}
