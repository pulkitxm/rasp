use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::ast::Node;
use crate::cop::Cx;
use crate::encoding::latin_1;
use crate::rewriter::{Corrector, Ranged};
use crate::source::{Range, RubyStr, Source, is_space};
use crate::tokens::Token;
use crate::width::display_width;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Both,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub side: Side,
    pub newlines: bool,
    pub whitespace: bool,
    pub continuations: bool,
}

impl Space {
    pub const BOTH: Self = Self {
        side: Side::Both,
        newlines: true,
        whitespace: false,
        continuations: false,
    };
    pub const LEFT: Self = Self {
        side: Side::Left,
        ..Self::BOTH
    };
    pub const RIGHT: Self = Self {
        side: Side::Right,
        ..Self::BOTH
    };

    #[must_use]
    pub const fn no_newlines(self) -> Self {
        Self {
            newlines: false,
            ..self
        }
    }
    #[must_use]
    pub const fn all_whitespace(self) -> Self {
        Self {
            whitespace: true,
            ..self
        }
    }
    #[must_use]
    pub const fn with_continuations(self) -> Self {
        Self {
            continuations: true,
            ..self
        }
    }
}

fn back(src: &Source, mut pos: usize, accept: impl Fn(char) -> bool) -> usize {
    while src.char_before(pos).is_some_and(&accept) {
        pos -= 1;
    }
    pos
}

fn forward(src: &Source, mut pos: usize, accept: impl Fn(char) -> bool) -> usize {
    while src.char(pos).is_some_and(&accept) {
        pos += 1;
    }
    pos
}

#[must_use]
pub const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

#[must_use]
pub fn with_surrounding_space<'a>(at: impl Ranged<'a>, space: Space) -> Range<'a> {
    let range = at.as_range();
    let src = range.src;
    let (mut begin, mut end) = (range.begin_pos(), range.end_pos());
    if space.side != Side::Right {
        begin = back(src, begin, is_blank);
        while space.continuations && begin >= 2 && src.slice(begin - 2, begin) == "\\\n" {
            begin -= 2;
        }
        if space.newlines {
            begin = back(src, begin, |c| c == '\n');
        }
        if space.whitespace {
            begin = back(src, begin, is_space);
        }
    }
    if space.side != Side::Left {
        end = forward(src, end, is_blank);
        while space.continuations && src.slice(end, end + 2) == "\\\n" {
            end += 2;
        }
        if space.newlines {
            end = forward(src, end, |c| c == '\n');
        }
        if space.whitespace {
            end = forward(src, end, is_space);
        }
    }
    src.range(begin, end)
}

#[must_use]
pub fn with_surrounding_comma<'a>(at: impl Ranged<'a>, side: Side) -> Range<'a> {
    let range = at.as_range();
    let (mut begin, mut end) = (range.begin_pos(), range.end_pos());
    if side != Side::Right {
        begin = back(range.src, begin, |c| c == ',');
    }
    if side != Side::Left {
        end = forward(range.src, end, |c| c == ',');
    }
    range.src.range(begin, end)
}

#[must_use]
pub fn by_whole_lines<'a>(at: impl Ranged<'a>, include_final_newline: bool) -> Range<'a> {
    let range = at.as_range();
    let src = range.src;
    let line = range.last_line();
    let has_return = src.char_before(src.line_end(line)) == Some('\r');
    let end = src.line_end(line) - usize::from(has_return) + usize::from(include_final_newline);
    src.range(src.line_start(range.line()), end.min(src.len()))
}

#[must_use]
pub fn for_statement_removal<'a>(at: impl Ranged<'a>) -> Range<'a> {
    let range = at.as_range();
    let rest = range
        .src
        .slice(range.end_pos(), range.src.line_end(range.last_line()))
        .trim_start_matches(is_space);
    if range.begins_its_line() && (rest.is_empty() || rest.starts_with('#')) {
        by_whole_lines(range, true)
    } else {
        with_surrounding_space(range, Space::RIGHT.no_newlines())
    }
}

#[must_use]
pub fn effective_column(range: Range<'_>) -> i64 {
    let bom = range.line() == 1 && range.src.raw.starts_with('\u{feff}');
    signed(range.column()) - i64::from(bom)
}

#[must_use]
pub fn column_offset_between(base: Range<'_>, range: Range<'_>) -> i64 {
    effective_column(base) - effective_column(range)
}

#[must_use]
pub fn signed(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[must_use]
pub fn spaces(count: usize) -> String {
    " ".repeat(count)
}

#[must_use]
pub fn display_column(range: Range<'_>) -> usize {
    display_width(
        range
            .src
            .slice(range.src.line_start(range.line()), range.begin_pos()),
    )
}

#[must_use]
pub fn is_within(inner: Range<'_>, outer: Range<'_>) -> bool {
    outer.contains(inner)
}

#[must_use]
pub fn is_comment_line(line: &str) -> bool {
    line.lstrip().starts_with('#')
}

#[must_use]
pub fn split<'t>(text: &'t str, separator: &str) -> Vec<&'t str> {
    let mut parts: Vec<_> = text.split(separator).collect();
    while parts.last().is_some_and(|part| part.is_empty()) {
        parts.pop();
    }
    parts
}

#[must_use]
pub fn contents_range<'a>(node: Node<'a>) -> Option<Range<'a>> {
    let (begin, end) = (node.loc_begin()?, node.loc_end()?);
    Some(begin.src.range(begin.end_pos(), end.begin_pos()))
}

#[must_use]
pub fn format_message(template: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = template.to_owned();
    for (name, value) in values {
        for form in [
            format!("%<{name}>s"),
            format!("%<{name}>d"),
            format!("%{{{name}}}"),
        ] {
            if out.contains(&form) {
                out = out.replace(&form, &value.to_string());
            }
        }
    }
    out.replace("%%", "%")
}

#[must_use]
pub fn side_space_range<'a>(range: Range<'a>, side: Side, include_newlines: bool) -> Range<'a> {
    let accept = |c: char| is_blank(c) || (include_newlines && c == '\n');
    match side {
        Side::Left => {
            let begin = back(range.src, range.begin_pos(), accept);
            range.src.range(begin, range.begin_pos())
        }
        Side::Right => {
            let end = forward(range.src, range.end_pos(), accept);
            range.src.range(range.end_pos(), end)
        }
        Side::Both => range,
    }
}

pub fn remove_space_between<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, left: &Token, right: &Token) {
    if cx.has_space_after(left) {
        fix.remove(side_space_range(left.range(cx.src), Side::Right, false));
    }
    if cx.has_space_before(right) {
        fix.remove(side_space_range(right.range(cx.src), Side::Left, false));
    }
}

pub fn add_space_between<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, left: &Token, right: &Token) {
    if !cx.has_space_after(left) {
        fix.insert_after(left.range(cx.src), " ");
    }
    if !cx.has_space_before(right) {
        fix.insert_before(right.range(cx.src), " ");
    }
}

#[must_use]
pub fn is_offending_empty_space(cx: &Cx<'_>, style: &str, left: &Token, right: &Token) -> bool {
    style == "space"
        && !(left.end + 1 == right.begin && cx.src.char(left.end as usize) == Some(' '))
}

#[must_use]
pub fn is_offending_empty_no_space(style: &str, left: &Token, right: &Token) -> bool {
    style == "no_space" && left.end != right.begin
}

pub fn empty_corrections<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    style: &str,
    left: &Token,
    right: &Token,
) {
    let range = cx.range(left.end as usize, right.begin as usize);
    if is_offending_empty_space(cx, style, left, right) {
        fix.remove(range);
        fix.insert_after(left.range(cx.src), " ");
    } else if is_offending_empty_no_space(style, left, right) {
        fix.remove(range);
    }
}

#[must_use]
pub fn extract_rhs<'a>(node: Node<'a>) -> Option<Node<'a>> {
    if node.is_call() {
        node.last_argument()
    } else if node.is_assignment() {
        node.expression()
    } else {
        None
    }
}

pub fn add_parentheses<'a>(node: Node<'a>, fix: &mut Corrector<'a>) {
    use crate::kind::Kind;
    let src = node.src();
    if node.is(Kind::Args) {
        let range = node.range();
        let space = with_surrounding_space(range, Space::LEFT);
        fix.replace(src.range(space.begin_pos(), range.begin_pos()), "(");
        fix.insert_after(range, ")");
        return;
    }
    let takes_arguments = node.is_dispatch()
        || node.is_any_def()
        || node.is_any_block()
        || node.is_any(&[Kind::Return, Kind::Break, Kind::Next]);
    if !takes_arguments {
        fix.wrap(node, "(", ")");
    } else if node.arguments().is_empty() {
        fix.insert_after(node, "()");
    } else {
        let selector = if node.is_any_def() {
            node.loc_name()
        } else {
            node.selector()
        };
        if let Some(selector) = selector {
            let begin = selector.end().resize(1);
            fix.remove(begin);
            fix.insert_before(begin, "(");
            fix.insert_after(node.range().end(), ")");
        }
    }
}

#[must_use]
pub fn is_double_quotes_required(text: &str) -> bool {
    let mut backslashes = 0_usize;
    for c in text.chars() {
        match c {
            '\'' => return true,
            '\\' => backslashes += 1,
            _ if backslashes % 2 == 1 && c != '"' => return true,
            _ => backslashes = 0,
        }
    }
    backslashes % 2 == 1
}

#[must_use]
pub fn is_unprintable(c: char) -> bool {
    static UNPRINTABLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Zl}\p{Zp}\p{Cn}]").unwrap());
    if c.is_ascii() {
        c.is_ascii_control()
    } else {
        UNPRINTABLE.is_match(c.encode_utf8(&mut [0; 4]))
    }
}

#[must_use]
pub fn inspect(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::from("\"");
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\x0c' => out.push_str("\\f"),
            '\x0b' => out.push_str("\\v"),
            '\x08' => out.push_str("\\b"),
            '\x07' => out.push_str("\\a"),
            '\x1b' => out.push_str("\\e"),
            '#' if matches!(chars.peek(), Some('{' | '$' | '@')) => out.push_str("\\#"),
            c if is_unprintable(c) && c > '\u{ffff}' => {
                _ = write!(out, "\\u{{{:X}}}", u32::from(c));
            }
            c if is_unprintable(c) => {
                _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[must_use]
pub fn inspect_bytes(bytes: &[u8]) -> String {
    let mut out = String::from("\"");
    for chunk in bytes.utf8_chunks() {
        let valid = inspect(chunk.valid());
        out.push_str(&valid[1..valid.len() - 1]);
        out.extend(chunk.invalid().iter().map(|byte| format!("\\x{byte:02X}")));
    }
    out.push('"');
    out
}

#[must_use]
pub fn escape_string(text: &str) -> String {
    let quoted = inspect(text);
    quoted[1..quoted.len() - 1].replace("\\\"", "\"")
}

#[must_use]
pub fn needs_escaping(text: &str) -> bool {
    is_double_quotes_required(&escape_string(text))
}

#[must_use]
pub fn to_string_literal(text: &str) -> String {
    if needs_escaping(text) {
        inspect(text)
    } else {
        single_quoted(text)
    }
}

fn single_quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace("\\\"", "\"");
    format!("'{text}'")
}

#[must_use]
pub fn inspect_binary(bytes: &[u8]) -> String {
    let is_shown_as_text =
        |byte: u8| byte.is_ascii_graphic() || matches!(byte, b' ' | b'\x07'..=b'\x0d' | b'\x1b');
    let mut out = String::from("\"");
    for chunk in bytes.chunk_by(|a, b| is_shown_as_text(*a) == is_shown_as_text(*b)) {
        match std::str::from_utf8(chunk) {
            Ok(text) if chunk.iter().copied().all(is_shown_as_text) => {
                let inspected = inspect(text);
                out.push_str(&inspected[1..inspected.len() - 1]);
            }
            _ => out.extend(chunk.iter().map(|byte| format!("\\x{byte:02X}"))),
        }
    }
    out.push('"');
    out
}

#[must_use]
pub fn inspect_name(name: &str) -> String {
    if name.is_ascii() {
        inspect_binary(name.as_bytes())
    } else {
        inspect(name)
    }
}

#[must_use]
pub fn escape_name(name: &str) -> String {
    unescape_quotes(&inspect_name(name))
}

#[must_use]
pub fn name_literal(name: &str) -> String {
    if is_double_quotes_required(&escape_name(name)) {
        inspect_name(name)
    } else {
        single_quoted(name)
    }
}

fn unescape_quotes(quoted: &str) -> String {
    quoted[1..quoted.len() - 1].replace("\\\"", "\"")
}

#[must_use]
pub fn inspect_str(node: Node<'_>) -> String {
    let bytes = node.child(0).bytes().unwrap_or_default();
    if node.src().binary().is_some() {
        inspect_binary(bytes)
    } else {
        inspect_bytes(bytes)
    }
}

#[must_use]
pub fn escape_str(node: Node<'_>) -> String {
    unescape_quotes(&inspect_str(node))
}

#[must_use]
pub fn str_text(node: Node<'_>) -> Cow<'_, str> {
    let bytes = node.child(0).bytes().unwrap_or_default();
    if node.src().binary().is_some() {
        Cow::Owned(latin_1(bytes))
    } else {
        String::from_utf8_lossy(bytes)
    }
}

#[must_use]
pub fn str_literal(node: Node<'_>) -> String {
    let bytes = node.child(0).bytes().unwrap_or_default();
    let is_utf_8 = std::str::from_utf8(bytes).is_ok();
    let is_valid = is_utf_8 || node.src().binary().is_some();
    if !is_valid || (is_utf_8 && is_double_quotes_required(&escape_str(node))) {
        inspect_str(node)
    } else {
        single_quoted(&str_text(node))
    }
}

#[cfg(test)]
mod tests {
    use super::inspect;

    #[test]
    fn inspects_text_like_ruby() {
        let text = "a\u{1}\u{1f}\u{7f}\u{85}é\u{200b}\u{202a}\u{feff}\u{378}\u{2028}\u{2065}\u{fffe}\u{e000}\u{10ffff}\u{1f600}#{x}\n";
        let expected = concat!(
            r#""a\u0001\u001F\u007F\u0085é"#,
            "\u{200b}\u{202a}\u{feff}",
            r"\u0378\u2028\u2065\uFFFE",
            "\u{e000}",
            r"\u{10FFFF}",
            "\u{1f600}",
            r#"\#{x}\n""#
        );
        assert_eq!(inspect(text), expected);
    }
}
