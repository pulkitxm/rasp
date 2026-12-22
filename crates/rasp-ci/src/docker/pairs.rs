use super::ast::Pair;
use super::cursor::{Cursor, Parsed, Stop, is_blank, is_space};

pub(super) fn pairs(cursor: &mut Cursor<'_>) -> Parsed<Vec<Pair>> {
    let mut pairs = Vec::new();
    loop {
        let key = key(cursor)?;
        if cursor.eat('=') {
            let value = segments(cursor, is_space, true)?;
            pairs.push(Pair { key, value });
        } else {
            cursor.blanks()?;
            if cursor.at_line_end() {
                return cursor.stop();
            }
            let value = cursor.rest_of_line()?;
            pairs.push(Pair { key, value });
            return Ok(pairs);
        }
        let _ = cursor.skip_blanks();
        if cursor.at_line_end() {
            return Ok(pairs);
        }
    }
}

fn key(cursor: &mut Cursor<'_>) -> Parsed<String> {
    let key = segments(
        cursor,
        |character| is_space(character) || character == '=',
        false,
    )?;
    if key.is_empty() && cursor.peek() != Some('=') {
        return cursor.stop();
    }
    Ok(key)
}

fn segments(cursor: &mut Cursor<'_>, ends: fn(char) -> bool, strict: bool) -> Parsed<String> {
    let mut text = String::new();
    let mut fresh = strict;
    let mut after_quote = false;
    loop {
        let continued = cursor.continues();
        if continued && !strict && !text.is_empty() {
            if after_quote && cursor.peek() == Some('=') {
                return cursor.stop();
            }
            while let Some(blank) = cursor.peek().filter(|&character| is_blank(character)) {
                text.push(blank);
                let _ = cursor.next();
            }
        }
        let resumed = cursor.here();
        while strict && cursor.continues() {
            let start = cursor.here();
            let end = cursor.skip_blanks_from(start);
            if !text.is_empty() {
                text.push_str(&cursor.raw_text(start, end));
            }
            cursor.position = end;
        }
        let skipped = fresh && continued && cursor.position <= resumed;
        match cursor.peek() {
            Some('"' | '\'') | None if skipped => return cursor.stop(),
            Some(quote @ ('"' | '\'')) => {
                let _ = cursor.next();
                quoted(cursor, quote, &mut text)?;
                fresh = strict;
                after_quote = true;
                continue;
            }
            Some(character) if character == cursor.escape => {
                if !escapes(cursor, ends, &mut text)? {
                    return Ok(text);
                }
            }
            Some(character) if !ends(character) => {
                text.push(character);
                let _ = cursor.next();
            }
            _ => return Ok(text),
        }
        fresh = false;
        after_quote = false;
    }
}

fn quoted(cursor: &mut Cursor<'_>, quote: char, text: &mut String) -> Parsed<()> {
    loop {
        match cursor.peek() {
            Some(character) if character == quote => {
                let _ = cursor.next();
                return Ok(());
            }
            None | Some('\n') => return cursor.stop(),
            Some(character) if character == cursor.escape => {
                let run = escape_run(cursor);
                let after = cursor.raw(cursor.here() + run);
                if run > 1 && after == Some(quote) {
                    return Err(Stop(cursor.here() + run));
                }
                if run == 1 && after == Some(quote) {
                    text.push(quote);
                    cursor.position = cursor.here() + 2;
                } else {
                    push_run(cursor, run, text);
                }
            }
            Some(character) => {
                text.push(character);
                let _ = cursor.next();
            }
        }
    }
}

fn escapes(cursor: &mut Cursor<'_>, ends: fn(char) -> bool, text: &mut String) -> Parsed<bool> {
    let run = escape_run(cursor);
    let start = cursor.here();
    let after = cursor.raw(start + run);
    if run > 1 {
        if after.is_some_and(|character| ends(character) && character != '\n') {
            return Err(Stop(start + run));
        }
        push_run(cursor, run, text);
        return Ok(after != Some('\n'));
    }
    match after {
        Some(character) if is_blank(character) => {
            text.push(character);
            cursor.position = start + 2;
        }
        _ => push_run(cursor, 1, text),
    }
    Ok(true)
}

fn escape_run(cursor: &Cursor<'_>) -> usize {
    let start = cursor.here();
    (start..cursor.end())
        .take_while(|&position| cursor.raw(position) == Some(cursor.escape))
        .count()
}

fn push_run(cursor: &mut Cursor<'_>, run: usize, text: &mut String) {
    let start = cursor.here();
    text.extend(std::iter::repeat_n(cursor.escape, run));
    cursor.position = start + run;
}
