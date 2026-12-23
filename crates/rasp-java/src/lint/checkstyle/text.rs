use super::Rule;
use crate::lint::{File, Finding};
use crate::text::span;
use crate::token::{Token, TokenKind};

pub(super) const RULES: &[Rule] = &[literals, escapes, long_suffix, comments];

const CONTROLS: &[(u32, u32)] = &[
    (0x0000, 0x0009),
    (0x000b, 0x000c),
    (0x000e, 0x001f),
    (0x0080, 0x009f),
    (0x00ad, 0x00ad),
    (0x034f, 0x034f),
    (0x070f, 0x070f),
    (0x180e, 0x180e),
    (0x200b, 0x200f),
    (0x202a, 0x202e),
    (0x2060, 0x2064),
    (0x206a, 0x206f),
    (0xfeff, 0xfeff),
    (0xfff9, 0xfffb),
];

const UNPRINTABLE: &[(u32, u32)] = &[
    (0x0000, 0x0000),
    (0x0009, 0x0009),
    (0x000b, 0x000c),
    (0x0020, 0x0020),
    (0x007f, 0x007f),
    (0x0085, 0x0085),
    (0x009f, 0x00a0),
    (0x00ad, 0x00ad),
    (0x04f9, 0x04f9),
    (0x05be, 0x05be),
    (0x05d0, 0x05d0),
    (0x05ea, 0x05ea),
    (0x05f3, 0x05f4),
    (0x0600, 0x0600),
    (0x0604, 0x0604),
    (0x061c, 0x061c),
    (0x06dd, 0x06dd),
    (0x06ff, 0x06ff),
    (0x070f, 0x070f),
    (0x0750, 0x0750),
    (0x077f, 0x077f),
    (0x0e00, 0x0e00),
    (0x0e7f, 0x0e7f),
    (0x1680, 0x1680),
    (0x180e, 0x180e),
    (0x1e00, 0x1e00),
    (0x2000, 0x200a),
    (0x200f, 0x200f),
    (0x2025, 0x2025),
    (0x2028, 0x2029),
    (0x202f, 0x202f),
    (0x205f, 0x205f),
    (0x2064, 0x2064),
    (0x2066, 0x206a),
    (0x206f, 0x206f),
    (0x20af, 0x20af),
    (0x2100, 0x2100),
    (0x213a, 0x213a),
    (0x3000, 0x3000),
    (0xd800, 0xd800),
    (0xf8ff, 0xf8ff),
    (0xfb50, 0xfb50),
    (0xfdff, 0xfdff),
    (0xfe70, 0xfe70),
    (0xfeff, 0xfeff),
    (0xff0e, 0xff0e),
    (0xff61, 0xff61),
    (0xffdc, 0xffdc),
    (0xfff9, 0xfffb),
    (0xffff, 0xffff),
];

const NAMED: [&str; 8] = ["08", "09", "0a", "0c", "0d", "20", "22", "27"];
const OCTAL: [&str; 9] = [
    "010", "011", "012", "014", "015", "040", "042", "047", "134",
];

const fn is_text(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::StringLiteral | TokenKind::CharLiteral | TokenKind::TextBlock
    )
}

fn content_start(token: Token) -> u32 {
    if token.kind == TokenKind::TextBlock {
        token.start + 3
    } else {
        token.start
    }
}

const fn is_unescaped_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

fn has_named_escape(text: &str) -> bool {
    text.match_indices('\\').any(|(at, _)| {
        let rest = span(text, at + 1, text.len());
        if let Some(code) = rest.strip_prefix("u00").and_then(|code| code.get(..2)) {
            let code = code.to_ascii_lowercase();
            return NAMED.contains(&code.as_str()) || code == "5c";
        }
        OCTAL.iter().any(|code| rest.starts_with(code))
    })
}

fn literals(file: &File<'_>, found: &mut Vec<Finding>) {
    for token in file.lexed.tokens.iter().filter(|token| is_text(token.kind)) {
        let text = file.token_text(*token);
        if text.contains(is_unescaped_space) {
            found.push(file.token_finding(
                "whitespaceCharactersMustBeEscaped",
                content_start(*token),
                "Write this whitespace character as an escape".to_owned(),
            ));
        }
        if has_named_escape(text) {
            found.push(file.token_finding(
                "IllegalTokenText",
                content_start(*token),
                "Use the short escape, such as `\\t`, for this character".to_owned(),
            ));
        }
    }
}

fn unicode_escapes(text: &str) -> impl Iterator<Item = u32> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let at = rest.find('\\')?;
            let after = rest.get(at + 1..)?;
            let code = after.trim_start_matches('u');
            if code.len() == after.len() {
                let mut chars = after.chars();
                _ = chars.next()?;
                rest = chars.as_str();
                continue;
            }
            rest = code;
            if let Some(value) = code
                .get(..4)
                .and_then(|code| u32::from_str_radix(code, 16).ok())
            {
                return Some(value);
            }
        }
    })
}

fn raw_escapes(text: &str) -> impl Iterator<Item = (usize, u32)> {
    text.match_indices('\\').filter_map(|(at, _)| {
        let after = span(text, at + 1, text.len());
        let code = after.trim_start_matches('u');
        let value = u32::from_str_radix(code.get(..4)?, 16).ok()?;
        (code.len() < after.len()).then_some((after.len() - code.len(), value))
    })
}

fn has(ranges: &[(u32, u32)], code: u32) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&code))
}

fn is_control(text: &str) -> bool {
    raw_escapes(text).all(|(_, code)| has(CONTROLS, code))
}

fn is_unprintable(text: &str) -> bool {
    raw_escapes(text).all(|(marks, code)| marks == 1 && has(UNPRINTABLE, code))
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
pub(super) struct Allowed {
    pub(super) control: bool,
    pub(super) unprintable: bool,
    pub(super) explained: bool,
    pub(super) whole: bool,
}

fn is_whole(text: &str) -> bool {
    let block = text
        .strip_prefix("\"\"\"")
        .and_then(|text| text.strip_suffix("\"\"\""));
    let content = block.map(strip_indent);
    let mut rest = content
        .as_deref()
        .unwrap_or_else(|| text.get(1..text.len() - 1).unwrap_or(""));
    while !rest.is_empty() {
        let after = rest.trim_start_matches('\\');
        rest = if after.len() < rest.len() {
            after_escape(after)
        } else if let Some(next) = rest.strip_prefix(['"', '\'', '\n']) {
            next
        } else {
            return false;
        };
    }
    true
}

fn after_escape(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix(['b', 'f', 'n', 'r', 's', 't']) {
        return rest;
    }
    let code = text.trim_start_matches('u');
    let is_unicode = code.len() < text.len()
        && code
            .get(..4)
            .is_some_and(|code| code.bytes().all(|byte| byte.is_ascii_hexdigit()));
    match code.split_at_checked(4) {
        Some((_, tail)) if is_unicode => tail,
        _ => text,
    }
}

fn strip_indent(block: &str) -> String {
    let mut lines: Vec<&str> = block.lines().skip(1).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        _ = lines.pop();
    }
    let width = lines
        .iter()
        .map(|line| line.len() - line.trim_start().len());
    let width = width.min().unwrap_or(0);
    let lines = lines.iter().map(|line| line.get(width..).unwrap_or(""));
    let lines: Vec<&str> = lines.map(str::trim_end).collect();
    lines.join("\n")
}

fn escapes(file: &File<'_>, found: &mut Vec<Finding>) {
    let allowed = Allowed {
        control: true,
        unprintable: true,
        explained: true,
        whole: false,
    };
    let rule = "AvoidEscapedUnicodeCharacters";
    unicode_literals(file, &allowed, |at, message| {
        found.push(file.token_finding(rule, at, message.to_owned()));
    });
}

pub(super) fn unicode_literals(
    file: &File<'_>,
    allowed: &Allowed,
    mut report: impl FnMut(u32, &'static str),
) {
    for token in file.lexed.tokens.iter().filter(|token| is_text(token.kind)) {
        let text = file.token_text(*token);
        let is_allowed = unicode_escapes(text).next().is_none()
            || (allowed.control && is_control(text))
            || (allowed.unprintable && is_unprintable(text))
            || (allowed.explained && is_explained(file, *token))
            || (allowed.whole && is_whole(text));
        if !is_allowed {
            let message =
                "Write the character itself, or explain the escape in a comment on this line";
            report(content_start(*token), message);
        }
    }
}

fn is_explained(file: &File<'_>, token: Token) -> bool {
    let line = file.line(token.end);
    let comments = &file.lexed.comments;
    let first = comments.partition_point(|comment| comment.start < token.end);
    let Some(last) = comments
        .iter()
        .skip(first)
        .take_while(|comment| file.line(comment.start) == line)
        .last()
    else {
        return false;
    };
    let Some(next) = file.next(last.end) else {
        return true;
    };
    file.line(next.start) > line
        && !matches!(
            next.kind,
            TokenKind::Operator
                | TokenKind::Assign
                | TokenKind::Dot
                | TokenKind::DoubleColon
                | TokenKind::LeftBracket
        )
        || (file.token_text(next) == ":" && file.line(next.start) > line)
}

fn long_suffix(file: &File<'_>, found: &mut Vec<Finding>) {
    for token in &file.lexed.tokens {
        if token.kind == TokenKind::LongLiteral && file.token_text(*token).ends_with('l') {
            let message = "End a `long` literal with `L`, `l` looks like `1`".to_owned();
            found.push(file.token_finding("UpperEll", token.start, message));
        }
    }
}

fn comments(file: &File<'_>, found: &mut Vec<Finding>) {
    for comment in &file.lexed.comments {
        let text = file.text(comment.start, comment.end);
        let content = text.strip_prefix("//").unwrap_or_else(|| {
            let text = text.strip_prefix("/*").unwrap_or(text);
            text.strip_suffix("*/").unwrap_or(text)
        });
        let mut lines = content.split(['\n', '\r']);
        if lines.clone().any(is_wrong_todo) {
            let message = "Write this as `TODO:` with a colon".to_owned();
            found.push(file.token_finding("TodoFormat", comment.start + 2, message));
        }
        if lines.any(is_box) {
            let message = "Do not draw boxes in comments".to_owned();
            found.push(file.token_finding("BoxComments", comment.start + 2, message));
        }
    }
}

fn is_wrong_todo(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t']);
    let Some((word, rest)) = line.split_at_checked(4) else {
        return false;
    };
    word.eq_ignore_ascii_case("todo")
        && !line.starts_with("TODO:")
        && !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
}

fn is_box(line: &str) -> bool {
    let line = line.trim_matches([' ', '\t']);
    line.len() >= 9
        && ['*', '=', '#']
            .iter()
            .any(|mark| line.chars().all(|c| c == *mark))
}
