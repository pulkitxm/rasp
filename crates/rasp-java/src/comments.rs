/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::input::{Tok, TokKind};
use crate::javadoc::try_format_javadoc;
use crate::text::{
    contains_break, is_guava_whitespace, is_identifier_part, is_identifier_start, lines, width,
};
use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;

#[derive(Debug)]
pub(crate) struct CommentsHelper<'a> {
    pub source: &'a str,
    pub format_javadoc: bool,
    pub markdown_positions: &'a [u32],
    pub max_width: i32,
    pub kept: Range<u32>,
    pub broken_javadoc: Cell<Option<u32>>,
}

const fn is_regex_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

const fn is_trim_space(c: char) -> bool {
    c <= ' '
}

#[must_use]
pub(crate) fn flat<'s>(tok: &Tok, source: &'s str) -> Cow<'s, str> {
    let text = tok.text(source);
    match tok.kind {
        TokKind::LineComment if !text.starts_with("// ") => {
            format!("// {}", text.strip_prefix("//").unwrap_or(text)).into()
        }
        TokKind::BlockComment => parameter_comment(text).map_or(Cow::Borrowed(text), Cow::Owned),
        _ => text.into(),
    }
}

fn parameter_comment(text: &str) -> Option<String> {
    let body = text
        .strip_prefix("/*")?
        .strip_suffix("*/")?
        .trim_matches(is_regex_space)
        .strip_suffix('=')?
        .trim_end_matches(is_regex_space);
    let name = body.strip_suffix("...").unwrap_or(body);
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(is_identifier_start) && chars.all(is_identifier_part);
    valid.then(|| format!("/* {body}= */"))
}

impl CommentsHelper<'_> {
    #[must_use]
    pub(crate) fn rewrite(&self, tok: &Tok, column: i32) -> Cow<'_, str> {
        let text = tok.text(self.source);
        if !tok.is_comment() {
            return text.into();
        }
        let line_comment = tok.kind == TokKind::LineComment;
        let markdown = line_comment && self.markdown_positions.binary_search(&tok.start).is_ok();
        let mut text = Cow::Borrowed(text);
        if self.format_javadoc && tok.is_javadoc(self.source) {
            if markdown {
                let formatted = self.javadoc(tok, &text, column);
                if lines(&formatted).all(|line| line.trim_start_matches(' ').starts_with("///")) {
                    return formatted.into();
                }
            } else if !line_comment {
                text = Cow::Owned(self.javadoc(tok, &text, column));
            }
        }
        if line_comment && self.kept.contains(&tok.start) {
            return text.trim_matches(is_guava_whitespace).to_owned().into();
        }
        if line_comment {
            return self.line_comment(&text, markdown, column).into();
        }
        if let Some(parameter) = parameter_comment(tok.text(self.source)) {
            return parameter.into();
        }
        if !contains_break(&text) {
            return match text {
                Cow::Borrowed(text) => text.trim_end_matches(is_guava_whitespace).into(),
                Cow::Owned(text) => text.into(),
            };
        }
        let lines: Vec<&str> = lines(&text)
            .map(|line| line.trim_end_matches(is_guava_whitespace))
            .collect();
        if is_javadoc_shaped(&lines) {
            indent_javadoc(&lines, column).into()
        } else {
            preserve_indentation(&lines, column).into()
        }
    }

    fn javadoc(&self, tok: &Tok, text: &str, column: i32) -> String {
        let column = usize::try_from(column).unwrap_or(0);
        let max_width = usize::try_from(self.max_width).unwrap_or(0);
        try_format_javadoc(text, column, max_width).unwrap_or_else(|_| {
            self.broken_javadoc.set(Some(tok.start));
            text.to_owned()
        })
    }

    fn line_comment(&self, text: &str, markdown: bool, column: i32) -> String {
        let mut out = String::new();
        for line in lines(text) {
            let line = line.trim_matches(is_guava_whitespace);
            if markdown {
                push_line(&mut out, line.trim_matches(is_trim_space), column);
            } else {
                self.wrap_line(&mut out, line, column);
            }
        }
        out
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn wrap_line(&self, out: &mut String, text: &str, column: i32) {
        let mut line = Cow::Borrowed(text);
        if is_missing_space(text) {
            let body = text.trim_start_matches('/');
            let slashes = text.strip_suffix(body).unwrap_or(text);
            line = format!("{slashes} {body}").into();
        }
        let limit = usize::try_from(self.max_width - column).unwrap_or(0);
        if !line.starts_with("// MOE:") {
            while width(&line) > limit {
                let split = last_space_within(&line, limit);
                let Some((head, tail)) = split.and_then(|at| line.split_at_checked(at)) else {
                    break;
                };
                push_line(out, head.trim_matches(is_trim_space), column);
                line = format!("//{tail}").into();
            }
        }
        push_line(out, line.trim_matches(is_trim_space), column);
    }
}

fn push_line(out: &mut String, line: &str, column: i32) {
    if !out.is_empty() {
        push_indent(out, column);
    }
    out.push_str(line);
}

fn push_indent(out: &mut String, column: i32) {
    out.push('\n');
    out.extend((0..column).map(|_| ' '));
}

fn is_missing_space(line: &str) -> bool {
    let body = line.trim_start_matches('/');
    if line.len() - body.len() < 2 {
        return false;
    }
    let Some(first) = body.chars().next() else {
        return false;
    };
    let non_nls = || {
        body.strip_prefix("$NON-NLS-").is_some_and(|rest| {
            let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            after.len() < rest.len() && after.starts_with('$')
        })
    };
    !is_regex_space(first) && !body.starts_with("noinspection") && !non_nls()
}

fn last_space_within(line: &str, limit: usize) -> Option<usize> {
    let mut units = 0;
    let mut found = None;
    for (at, c) in line.char_indices() {
        if units > limit {
            break;
        }
        if units > 2 && is_guava_whitespace(c) {
            found = Some(at);
        }
        units += c.len_utf16();
    }
    found
}

fn is_javadoc_shaped(lines: &[&str]) -> bool {
    let Some((first, rest)) = lines.split_first() else {
        return false;
    };
    let first = first.trim_matches(is_trim_space);
    first.starts_with("/**")
        || (first.starts_with("/*")
            && rest
                .iter()
                .all(|line| line.trim_matches(is_trim_space).starts_with('*')))
}

fn indent_javadoc(lines: &[&str], column: i32) -> String {
    let mut lines = lines.iter();
    let mut out = lines.next().map_or_else(String::new, |first| {
        first.trim_matches(is_trim_space).to_owned()
    });
    for line in lines {
        push_indent(&mut out, column + 1);
        let line = line.trim_matches(is_trim_space);
        if !line.starts_with('*') {
            out.push_str("* ");
        }
        out.push_str(line);
    }
    out
}

fn preserve_indentation(lines: &[&str], column: i32) -> String {
    let Some((first, rest)) = lines.split_first() else {
        return String::new();
    };
    let start = rest
        .iter()
        .filter_map(|line| {
            let at = line.find(|c| !is_guava_whitespace(c))?;
            line.split_at_checked(at).map(|(indent, _)| width(indent))
        })
        .min()
        .unwrap_or(0);
    let mut out = (*first).to_owned();
    for line in rest {
        push_indent(&mut out, column);
        out.push_str(skip_width(line, start));
    }
    out
}

fn skip_width(line: &str, count: usize) -> &str {
    if width(line) < count {
        return line;
    }
    let mut units = 0;
    for (at, c) in line.char_indices() {
        if units >= count {
            return line.split_at_checked(at).map_or(line, |(_, tail)| tail);
        }
        units += c.len_utf16();
    }
    ""
}
