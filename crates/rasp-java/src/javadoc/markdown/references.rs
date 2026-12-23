use super::html::{Closer, block_start};
use super::inline::{skip_autolink, skip_html};
use super::link::Cursor;
use crate::text::span;
use std::collections::HashSet;

const CODE_INDENT: usize = 4;

const TAB: usize = 4;

#[derive(Debug, Default)]
pub struct Indents {
    items: Vec<usize>,
}

impl Indents {
    pub fn content(&mut self, line: &str, after_blank: bool) -> Option<usize> {
        let (mut at, mut column) = skip_blanks(line, 0, 0);
        if after_blank {
            self.leave(column);
            if column >= self.parent() + CODE_INDENT {
                return None;
            }
        }
        loop {
            let rest = span(line, at, line.len());
            if rest.starts_with('>') {
                (at, column) = skip_blanks(line, at + 1, column + 1);
                continue;
            }
            let marker = marker_len(rest);
            if marker == 0 || column >= self.parent() + CODE_INDENT {
                return Some(at);
            }
            self.leave(column);
            let (next, next_column) = skip_blanks(line, at + marker, column + marker);
            let is_code = next_column - column - marker > CODE_INDENT || next == line.len();
            self.items.push(if is_code {
                column + marker + 1
            } else {
                next_column
            });
            if is_code {
                return (next == line.len()).then_some(next);
            }
            (at, column) = (next, next_column);
        }
    }

    fn parent(&self) -> usize {
        self.items.last().copied().unwrap_or(0)
    }

    fn leave(&mut self, column: usize) {
        while self.parent() > column {
            _ = self.items.pop();
        }
    }
}

fn columns(line: &str) -> usize {
    skip_blanks(line, 0, 0).1
}

fn skip_blanks(line: &str, mut at: usize, mut column: usize) -> (usize, usize) {
    for byte in line.bytes().skip(at) {
        match byte {
            b' ' => column += 1,
            b'\t' => column += TAB - column % TAB,
            _ => break,
        }
        at += 1;
    }
    (at, column)
}

fn marker_len(text: &str) -> usize {
    let after = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = text.len() - after.len();
    let markers = if digits == 0 { "-+*" } else { ".)" };
    let mut rest = after.chars();
    let is_marker = digits < 10 && rest.next().is_some_and(|c| markers.contains(c));
    let is_open = rest.next().is_none_or(char::is_whitespace);
    if is_marker && is_open { digits + 1 } else { 0 }
}

pub fn references(text: &str, mut report: impl FnMut(&str)) {
    if !text.contains('[') {
        return;
    }
    let mut defined = HashSet::new();
    let mut blocks = vec![String::new()];
    let mut fence: Option<&str> = None;
    let mut html: Option<Closer> = None;
    let mut after_blank = true;
    let mut indents = Indents::default();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some(open) = fence {
            if closes_fence(line, open) {
                fence = None;
            }
            continue;
        }
        if let Some(closer) = html {
            if closer.closes(line) || (closer == Closer::BlankLine && line.trim().is_empty()) {
                html = None;
            }
            continue;
        }
        if line.trim().is_empty() {
            blocks.push(String::new());
            after_blank = true;
            continue;
        }
        let Some(start) = indents.content(line, after_blank) else {
            continue;
        };
        let content = span(line, start, line.len()).trim_end();
        if let Some(open) = fence_marker(content) {
            fence = Some(open);
            blocks.push(String::new());
            continue;
        }
        if columns(line) < CODE_INDENT
            && content.starts_with('<')
            && let Some(closer) = block_start(content, after_blank)
        {
            html = (!closer.closes(line)).then_some(closer);
            continue;
        }
        if after_blank && let Some((label, target)) = definition(content) {
            if target.is_empty() && lines.next_if(|next| !next.trim().is_empty()).is_none() {
                continue;
            }
            _ = defined.insert(normal(label));
            continue;
        }
        after_blank = false;
        if let Some(block) = blocks.last_mut() {
            block.push_str(line);
            block.push('\n');
        }
    }
    for block in &blocks {
        inline(block, &mut |label| {
            if !defined.contains(&normal(label)) {
                report(&unescaped(label));
            }
        });
    }
}

#[must_use]
pub fn closes_fence(line: &str, open: &str) -> bool {
    let line = line.trim();
    line.starts_with(open)
        && open
            .chars()
            .next()
            .is_some_and(|marker| line.trim_start_matches(marker).is_empty())
}

#[must_use]
pub fn fence_marker(line: &str) -> Option<&str> {
    let marker = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = line.trim_start_matches(marker);
    let open = line.strip_suffix(rest)?;
    (open.len() >= 3 && !(marker == '`' && rest.contains('`'))).then_some(open)
}

fn definition(line: &str) -> Option<(&str, &str)> {
    let mut cursor = Cursor {
        text: line.as_bytes(),
        at: 1,
    };
    let labelled = line.starts_with('[') && cursor.skip_label_content();
    let label = line.get(1..cursor.at).filter(|_| labelled)?;
    let target = line.get(cursor.at..)?.strip_prefix("]:")?;
    (!label.trim().is_empty()).then_some((label, target.trim()))
}

fn normal(label: &str) -> String {
    let words: Vec<&str> = label.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

fn unescaped(label: &str) -> String {
    label.replace("\\[", "[").replace("\\]", "]")
}

struct Bracket {
    start: usize,
    is_image: bool,
    is_nested: bool,
}

fn inline(text: &str, report: &mut dyn FnMut(&str)) {
    let mut cursor = Cursor {
        text: text.as_bytes(),
        at: 0,
    };
    let mut open: Vec<Bracket> = Vec::new();
    while let Some(byte) = cursor.peek() {
        let start = cursor.at;
        cursor.at += 1;
        match byte {
            b'\\'
                if cursor
                    .peek()
                    .is_some_and(|next| next.is_ascii_punctuation()) =>
            {
                cursor.at += 1;
            }
            b'`' => skip_code(&mut cursor),
            b'<' => skip_angle(&mut cursor),
            b'[' => {
                if let Some(outer) = open.last_mut() {
                    outer.is_nested = true;
                }
                open.push(Bracket {
                    start: cursor.at,
                    is_image: start > 0 && text.as_bytes().get(start - 1) == Some(&b'!'),
                    is_nested: false,
                });
            }
            b']' => {
                let Some(bracket) = open.pop() else {
                    continue;
                };
                let mut target = cursor;
                if target.skip_inline_destination() {
                    cursor = target;
                    continue;
                }
                let own = (!bracket.is_nested).then(|| span(text, bracket.start, start));
                let label = following_label(text, &mut cursor).or(own);
                if let Some(label) = label.filter(|_| !bracket.is_image) {
                    report(label);
                }
            }
            _ => {}
        }
    }
}

fn following_label<'t>(text: &'t str, cursor: &mut Cursor<'_>) -> Option<&'t str> {
    let mut next = *cursor;
    if !next.next_is(b'[') {
        return None;
    }
    let start = next.at;
    if !next.skip_label_content() || next.is_at_end() {
        return None;
    }
    let label = span(text, start, next.at);
    next.at += 1;
    *cursor = next;
    (!label.trim().is_empty()).then_some(label)
}

fn skip_code(cursor: &mut Cursor<'_>) {
    let ticks = 1 + cursor.skip(|byte| byte == b'`');
    let mut end = *cursor;
    while end.find_byte(b'`').is_some() {
        if end.skip(|byte| byte == b'`') == ticks {
            *cursor = end;
            return;
        }
    }
}

fn skip_angle(cursor: &mut Cursor<'_>) {
    for skip in [skip_autolink, skip_html] {
        let mut end = *cursor;
        if skip(&mut end) {
            *cursor = end;
            return;
        }
    }
}
