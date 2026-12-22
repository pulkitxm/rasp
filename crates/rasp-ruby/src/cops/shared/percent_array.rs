use crate::ast::{Child, Node};
use crate::config::Value;
use crate::cop::Cx;
use crate::cops::shared::preferred_delimiters::preferred_delimiters;
use crate::kind::Kind;
use crate::source::{Range, is_space};
use crate::util::{
    escape_str, escape_string, inspect_str, is_double_quotes_required, signed, str_text,
};

#[must_use]
pub fn is_bracketed_array_of(kind: Kind, node: Node<'_>) -> bool {
    node.is_square_brackets()
        && node.child_count() > 0
        && node.child_nodes().all(|value| value.is(kind))
}

fn is_invalid_percent_array_context(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is(Kind::Send)
            && !parent.is_parenthesized()
            && parent.is_block_literal()
            && parent.arguments().contains(&node)
    })
}

fn is_allowed_bracket_array(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let min_size = cx.config.int("MinSize").unwrap_or(0);
    signed(node.child_count()) < min_size
        || (node.first_line()..node.last_line()).any(|line| cx.is_line_with_comment(line))
        || is_invalid_percent_array_context(node)
}

pub fn check_bracketed_array<'a>(cx: &Cx<'a>, node: Node<'a>, letter: char, message: &str) {
    if is_allowed_bracket_array(cx, node) || !cx.is_style("percent") {
        return;
    }
    cx.add(node, message, |fix| {
        match percent_literal(cx, node, letter) {
            Some(literal) => fix.replace(node, literal),
            None => cx.abort(),
        }
    });
}

pub fn check_percent_array<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    is_brackets_required: bool,
    items: &str,
    literal: fn(Node<'a>) -> String,
) {
    if !is_brackets_required && !cx.is_style("brackets") {
        return;
    }
    let array = bracketed_array(node, literal);
    let preferred = if array.contains('\n') {
        "an array literal `[...]`".to_owned()
    } else {
        format!("`{array}`")
    };
    let message = format!("Use {preferred} for an array of {items}.");
    cx.add(node, message, |fix| fix.replace(node, &array));
}

#[must_use]
pub fn interpolated_string_literal(node: Node<'_>) -> String {
    let contents: String = node
        .child_nodes()
        .map(|child| match child.kind() {
            Kind::Str => {
                let literal = inspect_str(child);
                literal[1..literal.len() - 1].to_owned()
            }
            Kind::Begin => child.source().to_owned(),
            _ => format!("#{{{}}}", child.source()),
        })
        .collect();
    format!("\"{contents}\"")
}

fn element_begin(element: Node<'_>) -> Range<'_> {
    let begin = element.range().begin();
    let is_bare_interpolation = element.is_any(&[Kind::Dstr, Kind::Dsym])
        && element
            .node(0)
            .is_some_and(|first| !first.is_any(&[Kind::Str, Kind::Begin]));
    if is_bare_interpolation {
        begin.adjust(-1, -1)
    } else {
        begin
    }
}

fn bracketed_array<'a>(node: Node<'a>, literal: fn(Node<'a>) -> String) -> String {
    let children: Vec<_> = node.child_nodes().collect();
    let (Some(first), Some(last), Some(open), Some(close)) = (
        children.first(),
        children.last(),
        node.loc_begin(),
        node.loc_end(),
    ) else {
        return "[]".to_owned();
    };
    let between = children.get(1).map_or(" ", |second| {
        first.range().end().join(element_begin(*second)).source()
    });
    let elements: Vec<_> = children.iter().map(|child| literal(*child)).collect();
    format!(
        "[{}{}{}]",
        open.end().join(element_begin(*first)).source(),
        elements.join(&format!(",{between}")),
        last.range().end().join(close.begin()).source()
    )
}

fn is_escaping_needed(word: Node<'_>) -> bool {
    match word.child(0) {
        Child::Sym(name) => {
            let literal = Value::Sym(name.to_owned()).inspect();
            let mut inner = literal.chars();
            inner.next();
            inner.next_back();
            is_double_quotes_required(&inner.as_str().replace("\\\"", "\""))
        }
        _ => is_double_quotes_required(&escape_str(word)),
    }
}

fn percent_literal(cx: &Cx<'_>, node: Node<'_>, letter: char) -> Option<String> {
    let is_escaped = node.child_nodes().any(is_escaping_needed);
    let letter = if is_escaped {
        letter.to_ascii_uppercase()
    } else {
        letter
    };
    let (open, close) = preferred_delimiters(cx, &format!("%{letter}"))?;
    let words: Vec<_> = node
        .child_nodes()
        .map(|word| word_content(word, is_escaped, (open, close)))
        .collect();
    let contents = if node.is_multiline() {
        multiline_words(node, &words)
    } else {
        words.join(" ")
    };
    Some(format!("%{letter}{open}{contents}{close}"))
}

fn word_content(word: Node<'_>, is_escaped: bool, (open, close): (char, char)) -> String {
    let mut content = match word.child(0) {
        Child::Sym(name) if is_escaped => escape_string(name),
        Child::Sym(name) => name.to_owned(),
        _ if is_escaped => escape_str(word),
        _ => str_text(word).into_owned(),
    };
    if open != close && content.matches(open).count() == content.matches(close).count() {
        return content;
    }
    for delimiter in [open, close] {
        content = content.replace(delimiter, &format!("\\{delimiter}"));
    }
    content
}

fn multiline_words(node: Node<'_>, words: &[String]) -> String {
    let lines: Vec<_> = node.source().split('\n').collect();
    let base = node.first_line();
    let mut previous = base;
    let mut out = String::new();
    for (index, (word, content)) in node.child_nodes().zip(words).enumerate() {
        let first = word.first_line();
        if first != previous {
            let skipped = lines
                .get(previous - base + 1..=first - base)
                .unwrap_or_default()
                .join("\n");
            let end = skipped.find(word.source()).unwrap_or(skipped.len());
            out.push('\n');
            out.push_str(&skipped[..end]);
        } else if index > 0 || first != base {
            out.push(' ');
        }
        previous = word.last_line();
        out.push_str(content);
    }
    let last = lines.last().copied().unwrap_or_default();
    let rest = last.trim_start_matches(is_space);
    if rest.starts_with(']') {
        out.push('\n');
        out.push_str(&last[..last.len() - rest.len()]);
    }
    out
}
