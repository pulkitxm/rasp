use std::borrow::Cow;
use std::ops::RangeInclusive;

use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::line_length::line_length;
use crate::kind::Kind;
use crate::source::is_space;
use crate::util::signed;

crate::regexes! {
    DOUBLE_THEN_SINGLE = r#"" *\\\n\s*'"#;
    SINGLE_THEN_DOUBLE = r#"' *\\\n\s*""#;
    SAME_QUOTES = r#"" *\\\n\s*"|' *\\\n\s*'"#;
}

#[must_use]
pub fn is_suitable_as_single_line(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let lines = node.first_line()..=node.last_line();
    !cx.comments
        .iter()
        .any(|comment| lines.contains(&comment.line()))
        && is_safe_to_split(node)
        && !is_too_long(cx, lines)
}

#[must_use]
pub fn is_too_long(cx: &Cx<'_>, lines: RangeInclusive<usize>) -> bool {
    cx.max_line_length().is_some_and(|max| {
        let last = (*lines.end()).min(cx.line_count());
        let source: Vec<_> = (*lines.start()..=last).map(|line| cx.line(line)).collect();
        line_length(cx, &to_single_line(&source.join("\n"))) > signed(max)
    })
}

fn is_safe_to_split(node: Node<'_>) -> bool {
    !node.descendants().any(|child| match child.kind() {
        Kind::If
        | Kind::Case
        | Kind::Kwbegin
        | Kind::Def
        | Kind::Defs
        | Kind::Rescue
        | Kind::Ensure => true,
        Kind::Dstr => child.is_heredoc(),
        Kind::Str => {
            child.is_heredoc()
                || child
                    .child(0)
                    .bytes()
                    .is_some_and(|bytes| bytes.contains(&b'\n'))
        }
        Kind::Begin | Kind::Sym => child.is_multiline(),
        _ => false,
    })
}

#[must_use]
pub fn to_single_line(source: &str) -> String {
    let mut text = Cow::Borrowed(source);
    if source.contains('\\') {
        for (pattern, with) in [
            (&DOUBLE_THEN_SINGLE, "\" + '"),
            (&SINGLE_THEN_DOUBLE, "' + \""),
            (&SAME_QUOTES, ""),
        ] {
            text = Cow::Owned(pattern.replace_all(&text, |_| with.to_owned()));
        }
    }
    join_lines(&join_chains(&text))
}

fn starts_with_call(text: &str) -> bool {
    text.strip_prefix('&')
        .unwrap_or(text)
        .strip_prefix('.')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
}

fn join_chains(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\n') {
        let next = rest[at..].trim_start_matches(is_space);
        out.push_str(&rest[..at]);
        if !starts_with_call(next) {
            out.push_str(&rest[at..rest.len() - next.len()]);
        }
        rest = next;
    }
    out.push_str(rest);
    out
}

fn join_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(|c| is_space(c) || c == '\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let next = rest.trim_start_matches(is_space);
        let space = &rest[..rest.len() - next.len()];
        if let Some(after) = next.strip_prefix("\\\n") {
            out.push(' ');
            rest = after.trim_start_matches(is_space);
        } else if space.contains('\n') {
            out.push(' ');
            rest = next;
        } else {
            let kept = space.len().max(1);
            out.push_str(&rest[..kept]);
            rest = &rest[kept..];
        }
    }
    out.push_str(rest);
    out
}
