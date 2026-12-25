use super::cursor::{Cursor, is_blank};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Newlines {
    Refused,
    InsideStrings,
}

pub(super) fn array(cursor: &mut Cursor<'_>, newlines: Newlines) -> Option<Vec<String>> {
    let start = cursor.position;
    let words = array_words(cursor, newlines);
    if words.is_none() {
        cursor.position = start;
    }
    words
}

fn array_words(cursor: &mut Cursor<'_>, newlines: Newlines) -> Option<Vec<String>> {
    if !cursor.eat('[') {
        return None;
    }
    let mut words = Vec::new();
    skip(cursor);
    if cursor.eat(']') {
        return Some(words);
    }
    loop {
        skip(cursor);
        words.push(string(cursor, newlines)?);
        skip(cursor);
        if cursor.eat(']') {
            return Some(words);
        }
        if !cursor.eat(',') {
            return None;
        }
    }
}

fn skip(cursor: &mut Cursor<'_>) {
    while cursor.peek().is_some_and(is_blank) {
        let _ = cursor.next();
    }
}

fn string(cursor: &mut Cursor<'_>, newlines: Newlines) -> Option<String> {
    if !cursor.eat('"') {
        return None;
    }
    let mut text = String::new();
    loop {
        match cursor.next()? {
            '"' => return Some(text),
            '\n' if newlines == Newlines::Refused => return None,
            character if character == cursor.escape => {
                if closes_after_run(cursor) {
                    return None;
                }
                text.push(escaped(cursor)?);
            }
            character => text.push(character),
        }
    }
}

fn closes_after_run(cursor: &Cursor<'_>) -> bool {
    let start = cursor.position;
    let run = cursor
        .raw_while(start, |character| character == cursor.escape)
        .len();
    run > 0 && cursor.raw(start + run) == Some('"')
}

fn escaped(cursor: &mut Cursor<'_>) -> Option<char> {
    match cursor.next()? {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'b' => Some('\u{8}'),
        'f' => Some('\u{c}'),
        'u' => unicode(cursor),
        '\n' => None,
        character => Some(character),
    }
}

fn unicode(cursor: &mut Cursor<'_>) -> Option<char> {
    let mut code = 0;
    for _ in 0..4 {
        code = code * 16 + cursor.next()?.to_digit(16)?;
    }
    Some(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER))
}
