use crate::count::Count;
use std::borrow::Cow;
use std::collections::HashMap;

use crate::config::{Config, FloatLiteralTrailingZero, HexLiteralCase, StyleEdition};
use crate::syntax::lexer::{Cursor, FrontmatterAllowed, LiteralKind, TokenKind, strip_shebang};
use crate::syntax::session::{Edition, current_edition};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node<'a> {
    Leaf(&'a str),
    Group(&'a str, Vec<Self>),
}

use Node::{Group, Leaf};

pub(crate) struct Source<'a> {
    pub(crate) nodes: Vec<Node<'a>>,
    comments: Vec<&'a str>,
    operators: Vec<&'a str>,
}

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "every option allows one kind of change"
)]
struct Allowed {
    strings: bool,
    floats: bool,
    hex_case: bool,
    comments: bool,
    comment_code: bool,
    doc_attributes: bool,
    wildcards: bool,
    impl_items: bool,
    loop_semicolons: bool,
    tries: bool,
}

impl Allowed {
    fn new(config: &Config) -> Self {
        Self {
            strings: config.format_strings(),
            floats: config.float_literal_trailing_zero() != FloatLiteralTrailingZero::Preserve,
            hex_case: config.hex_literal_case() != HexLiteralCase::Preserve,
            comments: config.wrap_comments()
                || config.normalize_comments()
                || config.normalize_doc_attributes()
                || config.format_code_in_doc_comments(),
            comment_code: config.format_code_in_doc_comments(),
            doc_attributes: config.normalize_doc_attributes(),
            wildcards: config.condense_wildcard_suffixes(),
            impl_items: config.reorder_impl_items(),
            loop_semicolons: config.style_edition() >= StyleEdition::Edition2027,
            tries: config.use_try_shorthand(),
        }
    }
}

pub(crate) fn changed_token(before: &str, after: &str, config: &Config) -> Option<String> {
    let allowed = Allowed::new(config);
    let before = &canonical_literals(before, allowed);
    let after = after.replace("\r\n", "\n");
    let after = &canonical_literals(&after, allowed);
    let (Some(mut before), Some(mut after)) = (read(before), read(after)) else {
        return Some("unbalanced delimiters".to_owned());
    };
    for source in [&mut before, &mut after] {
        if allowed.doc_attributes {
            source.nodes =
                take_doc_attributes(std::mem::take(&mut source.nodes), &mut source.comments);
        }
        if allowed.wildcards || allowed.impl_items || allowed.loop_semicolons {
            loosen(&mut source.nodes, allowed);
        }
    }
    let mut before_comments = comment_parts(&before.comments, allowed);
    let mut after_comments = comment_parts(&after.comments, allowed);
    if allowed.comments {
        keep_missing(&mut before_comments, &after_comments, allowed);
        after_comments.clear();
    }
    let mut before_tokens = Vec::new();
    let mut after_tokens = Vec::new();
    flatten(&normalize(before.nodes, Place::Other), &mut before_tokens);
    flatten(&normalize(after.nodes, Place::Other), &mut after_tokens);
    before.operators.sort_unstable();
    after.operators.sort_unstable();
    first_difference(&before_tokens, &after_tokens)
        .or_else(|| first_difference(&before.operators, &after.operators))
        .or_else(|| first_difference(&before_comments, &after_comments))
}

fn canonical_literals(text: &str, allowed: Allowed) -> Cow<'_, str> {
    if !(allowed.strings || allowed.floats || allowed.hex_case) {
        return Cow::Borrowed(text);
    }
    let shebang = strip_shebang(text).unwrap_or(0);
    let (first, rest) = text.split_at_checked(shebang).unwrap_or(("", text));
    let mut out = first.to_owned();
    let mut dots = 0_usize;
    for (kind, literal) in tokens(rest) {
        let is_index = dots == 1;
        if literal == "." {
            dots = dots.plus(1);
        } else if !is_trivia(kind) {
            dots = 0;
        }
        match kind {
            _ if is_index => out.push_str(literal),
            TokenKind::Literal {
                kind:
                    LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
                ..
            } if allowed.strings => out.extend(string_lines(literal).map(|line| {
                line.strip_suffix("\\\n")
                    .or_else(|| line.strip_suffix('\\'))
                    .unwrap_or(line)
            })),
            TokenKind::Literal {
                kind: LiteralKind::Float { .. } | LiteralKind::Int { .. },
                ..
            } if allowed.floats && is_float(literal) => push_float(literal, &mut out),
            TokenKind::Literal {
                kind: LiteralKind::Int { .. },
                ..
            } if allowed.hex_case && literal.starts_with("0x") => {
                out.push_str(&literal.to_ascii_lowercase());
            }
            _ => out.push_str(literal),
        }
    }
    Cow::Owned(out)
}

fn is_trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
    )
}

fn is_float(literal: &str) -> bool {
    !literal.starts_with("0x")
        && (literal.contains(['.', 'e', 'E'])
            || literal.ends_with("f32")
            || literal.ends_with("f64"))
}

fn push_float(literal: &str, out: &mut String) {
    let end = literal
        .find(|c: char| !c.is_ascii_digit() && c != '_')
        .unwrap_or(literal.len());
    let (whole, rest) = literal.split_at_checked(end).unwrap_or((literal, ""));
    let rest = rest.strip_prefix('.').unwrap_or(rest);
    let suffix = rest.trim_start_matches(['0', '_']);
    let is_zero = !suffix.starts_with(|c: char| c.is_ascii_digit());
    out.push_str(whole);
    out.push('.');
    out.push_str(if is_zero { suffix } else { rest });
}

fn keep_missing(before: &mut Vec<String>, after: &[String], allowed: Allowed) {
    let mut known: HashMap<&str, usize> = HashMap::new();
    for word in after {
        let count = known.entry(word).or_default();
        *count = count.plus(1);
    }
    before.retain(|word| match known.get_mut(word.as_str()) {
        Some(0) | None => true,
        Some(count) => {
            *count = count.minus(usize::from(!allowed.comment_code));
            false
        }
    });
}

fn comment_parts(comments: &[&str], allowed: Allowed) -> Vec<String> {
    let mut parts: Vec<String> = if allowed.comments {
        comments
            .iter()
            .flat_map(|text| words(&text.replace("\\n", " ")).collect::<Vec<_>>())
            .collect()
    } else {
        comments
            .iter()
            .flat_map(|text| comment_lines(text))
            .collect()
    };
    parts.sort_unstable();
    parts
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
}

fn take_doc_attributes<'a>(nodes: Vec<Node<'a>>, comments: &mut Vec<&'a str>) -> Vec<Node<'a>> {
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            Group("[", inner)
                if matches!(inner.as_slice(), [Leaf("doc"), Leaf("="), Leaf(_), ..])
                    && inner.iter().all(|node| matches!(node, Leaf(_)))
                    && matches!(out.as_slice(), [.., Leaf("#")] | [.., Leaf("#"), Leaf("!")]) =>
            {
                while matches!(out.last(), Some(Leaf("#" | "!"))) {
                    _ = out.pop();
                }
                comments.extend(inner.iter().skip(2).filter_map(|node| match node {
                    Leaf(text) => Some(text.trim_start_matches('r')),
                    Group(..) => None,
                }));
            }
            Group(open, inner) => out.push(Group(open, take_doc_attributes(inner, comments))),
            Leaf(_) => out.push(node),
        }
    }
    out
}

fn loosen(nodes: &mut [Node<'_>], allowed: Allowed) {
    let mut holds_items = false;
    let mut is_loop = false;
    let mut nodes = nodes.iter_mut().peekable();
    while let Some(node) = nodes.next() {
        match node {
            Leaf("impl" | "trait") => holds_items = true,
            Leaf(";" | "fn") => holds_items = false,
            Leaf("for" | "while" | "loop") => is_loop = true,
            Leaf(_) => {}
            Group(open, inner) => {
                loosen(inner, allowed);
                let is_argument = is_one_of(nodes.peek().map(|node| &**node), &[">", ","]);
                if *open == "(" && allowed.wildcards {
                    condense_wildcards(inner);
                }
                if *open == "{" && !is_argument {
                    if holds_items && allowed.impl_items {
                        sort_impl_items(inner);
                    }
                    if is_loop && allowed.loop_semicolons && inner.last() == Some(&Leaf(";")) {
                        _ = inner.pop();
                    }
                    holds_items = false;
                    is_loop = false;
                }
            }
        }
    }
}

fn condense_wildcards(nodes: &mut Vec<Node<'_>>) {
    let kept = nodes
        .iter()
        .rposition(|node| !matches!(node, Leaf("_" | "," | ".")))
        .map_or(0, |last| last.plus(1));
    if nodes.iter().skip(kept).any(|node| *node != Leaf(",")) {
        nodes.truncate(kept);
        nodes.push(Leaf(".."));
    }
}

fn sort_impl_items(nodes: &mut Vec<Node<'_>>) {
    let mut items: Vec<Vec<Node<'_>>> = nodes
        .split_inclusive(|node| matches!(node, Leaf(";") | Group("{", _)))
        .map(<[Node<'_>]>::to_vec)
        .collect();
    items.sort_by_cached_key(|item| format!("{item:?}"));
    *nodes = items.concat();
}

fn first_difference<T: AsRef<str> + PartialEq>(before: &[T], after: &[T]) -> Option<String> {
    let index = before
        .iter()
        .zip(after)
        .position(|(before, after)| before != after)
        .unwrap_or_else(|| before.len().min(after.len()));
    let changed = before.get(index).or_else(|| after.get(index))?;
    Some(changed.as_ref().to_owned())
}

fn flatten<'a>(nodes: &[Node<'a>], out: &mut Vec<&'a str>) {
    for node in nodes {
        match node {
            Leaf(text) => out.push(text),
            Group(open, inner) => {
                out.push(open);
                flatten(inner, out);
                out.push("end");
            }
        }
    }
}

pub(crate) fn read(text: &str) -> Option<Source<'_>> {
    let shebang = strip_shebang(text).unwrap_or(0);
    let (first, rest) = text.split_at_checked(shebang)?;
    let mut comments = Vec::new();
    let mut stack: Vec<(&str, Vec<Node<'_>>)> = vec![("", Vec::new())];
    if !first.is_empty() {
        let command = first.trim_start_matches("#!").trim();
        stack.last_mut()?.1.push(Leaf(command));
    }
    let mut operators = Vec::new();
    let mut previous = "";
    let mut after_colon = false;
    for (kind, text) in tokens(rest) {
        let is_colon = kind == TokenKind::Colon;
        let before_token = std::mem::replace(&mut previous, text);
        if kind == TokenKind::Eq && ASSIGNING.contains(&before_token) {
            operators.push(before_token);
        }
        match kind {
            TokenKind::Whitespace => {}
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => {
                comments.push(text);
            }
            TokenKind::OpenParen | TokenKind::OpenBrace | TokenKind::OpenBracket => {
                stack.push((text, Vec::new()));
            }
            TokenKind::CloseParen | TokenKind::CloseBrace | TokenKind::CloseBracket => {
                let (open, nodes) = stack.pop()?;
                if !matches!((open, text), ("(", ")") | ("[", "]") | ("{", "}")) {
                    return None;
                }
                stack.last_mut()?.1.push(Group(open, nodes));
            }
            TokenKind::Colon if after_colon => {
                *stack.last_mut()?.1.last_mut()? = Leaf("::");
                after_colon = false;
                continue;
            }
            TokenKind::Literal {
                kind:
                    LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
                ..
            } => stack.last_mut()?.1.extend(string_lines(text).map(Leaf)),
            TokenKind::Literal {
                kind: LiteralKind::Float { .. },
                ..
            } => {
                let nodes = &mut stack.last_mut()?.1;
                let (first, second) = text
                    .split_once('.')
                    .map_or((text, None), |(first, second)| (first, Some(second)));
                nodes.push(Leaf(first));
                if let Some(second) = second {
                    nodes.push(Leaf("."));
                    nodes.extend((!second.is_empty()).then_some(Leaf(second)));
                }
            }
            _ => stack.last_mut()?.1.push(Leaf(text)),
        }
        after_colon = is_colon;
    }
    let nodes = stack.pop()?.1;
    stack.is_empty().then_some(Source {
        nodes,
        comments,
        operators,
    })
}

const JOINED: [&str; 24] = [
    "<<=", ">>=", "...", "..=", "&&", "||", "<<", ">>", "==", "!=", "<=", ">=", "->", "=>", "::",
    "..", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=",
];

fn telling_tokens(text: &str, allowed: Allowed) -> (usize, Vec<Cow<'_, str>>) {
    let mut found = Vec::new();
    let mut closing = 0;
    let mut joined_until = 0;
    let mut start = 0;
    let mut previous = "";
    let mut may_lose_paren = false;
    for (kind, token) in tokens(text) {
        let rest = text.get(start..).unwrap_or_default();
        let at = start;
        start = start.plus(token.len());
        if let TokenKind::LineComment { doc_style: Some(_) }
        | TokenKind::BlockComment {
            doc_style: Some(_), ..
        } = kind
            && !allowed.comments
        {
            found.push(doc_text(token));
        }
        if at < joined_until || is_trivia(kind) {
            continue;
        }
        let after_dot = previous == ".";
        let opens_rewritten = may_lose_paren && previous == "!";
        may_lose_paren = token == "vec"
            || allowed.tries && matches!(token, "try" | "r#try")
            || may_lose_paren && token == "!";
        previous = token;
        if let Some(joined) = JOINED.iter().find(|joined| rest.starts_with(**joined)) {
            joined_until = at.plus(joined.len());
            if previous == "|" && *joined == "||" {
                found.push(Cow::Borrowed("|"));
            }
            previous = joined;
            if matches!(*joined, ">>" | ">=" | ">>=") {
                closing = closing.plus(joined.len().minus(1));
            } else {
                found.push(Cow::Borrowed(*joined));
            }
        } else if let TokenKind::Literal {
            kind: LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
            ..
        } = kind
        {
            if !allowed.strings {
                found.push(Cow::Owned(string_value(token)));
            }
        } else if let TokenKind::Literal { kind, .. } = kind {
            let is_number = matches!(kind, LiteralKind::Int { .. } | LiteralKind::Float { .. });
            if is_number && allowed.floats || !is_number && allowed.strings {
                continue;
            }
            if after_dot {
                found.extend(
                    token
                        .split('.')
                        .filter(|part| !part.is_empty())
                        .map(Cow::Borrowed),
                );
            } else {
                found.push(Cow::Owned(token.to_ascii_lowercase()));
            }
        } else if matches!(token, "for" | "in" | "&") || token == "(" && !opens_rewritten {
            found.push(Cow::Borrowed(token));
        }
    }
    (closing, found)
}

fn doc_text(comment: &str) -> Cow<'_, str> {
    if !comment.contains('\n') {
        return Cow::Borrowed(doc_line(comment));
    }
    let lines: Vec<&str> = comment
        .lines()
        .map(|line| doc_line(line.trim_start()))
        .collect();
    Cow::Owned(lines.join("\n"))
}

fn doc_line(line: &str) -> &str {
    let line = line.trim_end_matches('\r');
    let breaks_line = line.ends_with("  ");
    if breaks_line { line } else { line.trim_end() }
}

fn string_value(literal: &str) -> String {
    let mut lines = literal.split("\\\n");
    let mut value = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        let slashes = value.len().minus(value.trim_end_matches('\\').len());
        if slashes & 1 == 1 {
            value.push_str("\\\n");
            value.push_str(line);
        } else {
            value.push_str(line.trim_start_matches([' ', '\t', '\n', '\r']));
        }
    }
    value
}

pub(crate) fn same_macro_tokens(before: &str, after: &str, config: &Config) -> bool {
    let allowed = Allowed::new(config);
    let (before_closing, before) = telling_tokens(before, allowed);
    let (after_closing, after) = telling_tokens(after, allowed);
    after_closing <= before_closing && before == after
}

const ASSIGNING: [&str; 12] = ["=", "!", "<", "+", "-", "*", "/", "%", "^", "&", "|", "."];

fn tokens(text: &str) -> impl Iterator<Item = (TokenKind, &str)> {
    let mut rest = text;
    let mut lexer = Cursor::new(text, FrontmatterAllowed::Yes);
    std::iter::from_fn(move || {
        let token = lexer.advance_token();
        if token.kind == TokenKind::Eof {
            return None;
        }
        let is_guard = token.kind == TokenKind::GuardedStrPrefix;
        let (kind, len) = if is_guard {
            (TokenKind::Pound, 1)
        } else {
            (token.kind, token.len as usize)
        };
        let (text, tail) = rest.split_at_checked(len)?;
        rest = tail;
        if is_guard {
            lexer = Cursor::new(rest, FrontmatterAllowed::No);
        }
        Some((kind, text))
    })
}

fn string_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut escaped = false;
        let end = rest.find(|c| {
            let continues = escaped && c == '\n';
            escaped = !escaped && c == '\\';
            continues
        });
        let (line, tail) = rest.split_at_checked(end.unwrap_or(rest.len()))?;
        rest = tail.trim_start_matches([' ', '\t', '\n', '\r']);
        (!line.is_empty()).then_some(line)
    })
}

fn comment_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .flat_map(|line| line.split("//"))
        .filter_map(|line| {
            let words: String = line.split_whitespace().collect();
            let words = words.trim_matches(['/', '*', '!']);
            (!words.is_empty()).then(|| words.to_owned())
        })
        .chain(marker(text))
}

fn marker(text: &str) -> Option<String> {
    let is_doc = text.starts_with("///") && !text.starts_with("////");
    let marker = match text.get(..3) {
        Some("//!") => "//!",
        Some("///") if is_doc => "///",
        Some("/*!") => "/*!",
        Some("/**") if !matches!(text.get(3..4), Some("*" | "/")) => "/**",
        _ if text.starts_with("//") => "//",
        _ => return None,
    };
    Some(marker.to_owned())
}

fn is_group(node: Option<&Node<'_>>, delimiter: &str) -> bool {
    matches!(node, Some(Group(open, _)) if *open == delimiter)
}

fn is_leaf(node: Option<&Node<'_>>, text: &str) -> bool {
    matches!(node, Some(Leaf(leaf)) if *leaf == text)
}

fn is_one_of(node: Option<&Node<'_>>, texts: &[&str]) -> bool {
    matches!(node, Some(Leaf(leaf)) if texts.contains(leaf))
}

fn is_word(node: &Node<'_>) -> bool {
    matches!(node, Leaf(text) if text.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Tuple,
    MacroArms,
    Fields,
    Other,
}

#[expect(
    clippy::too_many_lines,
    reason = "every kind of token is handled in one place"
)]
fn normalize<'a>(nodes: Vec<Node<'a>>, place: Place) -> Vec<Node<'a>> {
    let may_be_tuple = place == Place::Tuple;
    let mut nodes = nodes;
    nodes.dedup_by(|node, previous| *node == Leaf(";") && previous == node);
    let nodes = sort_items(&nodes);
    let has_arms = nodes.windows(2).any(|pair| pair == [Leaf("="), Leaf(">")]);
    let mut out: Vec<Node<'a>> = Vec::with_capacity(nodes.len());
    let mut leaves_block = false;
    let mut opened = 0_usize;
    let mut header = LoopHeader::default();
    let mut after_loop = false;
    let mut nodes = nodes.into_iter().peekable();
    let mut previous: Option<Node<'a>> = None;
    let mut pipes = 0_usize;
    let mut after_operator = false;
    while let Some(node) = nodes.next() {
        let next = nodes.peek();
        let after_arrow = out.ends_with(&[Leaf("="), Leaf(">")]);
        let raw = match &node {
            Leaf(text) => Leaf(text),
            Group(open, _) => Group(open, Vec::new()),
        };
        if let Leaf(text) = node {
            header.word(text, previous.as_ref(), next, after_arrow);
        }
        match node {
            Leaf(",") => {
                leaves_block = leaves_block && opened > 0;
                let ends_list = is_one_of(next, &[">", "=", ";"])
                    || is_leaf(next, "|") && pipes & 1 == 1
                    || is_group(next, "{") && has_where(&out)
                    || next.is_none() && out == [Leaf("."), Leaf(".")];
                if !(has_arms
                    || ends_list
                    || next.is_none() && (!may_be_tuple || out.contains(&node)))
                {
                    out.push(node);
                }
            }
            Leaf(";") => {
                let redundant = next.is_none() && (leaves_block || has_arms)
                    || after_loop && matches!(out.last(), Some(Group("{", _)));
                leaves_block = false;
                header = LoopHeader::default();
                if !(redundant || matches!(previous, None | Some(Leaf(";")))) {
                    out.push(node);
                }
            }
            Leaf("|")
                if (matches!(previous, None | Some(Leaf("," | ":"))) && pipes & 1 == 0
                    || matches!(previous, Some(Leaf("let" | "for"))))
                    && !is_leaf(next, "|")
                    || has_arms
                        && (matches!(previous, Some(Group("{", _)))
                            || matches!(
                                out.as_slice(),
                                [.., Leaf("#"), Group("[", _)]
                                    | [.., Leaf("#"), Leaf("!"), Group("[", _)]
                            )) =>
            {
                pipes = pipes.plus(1);
            }
            Leaf("::") if is_leaf(next, "<") || is_group(next, "(") => {}
            Leaf("+")
                if next.is_none()
                    || is_one_of(next, &[",", ">", "=", ";", ":", "where"])
                    || is_group(next, "{") => {}
            Leaf(":") if is_one_of(next, &[",", ">", "=", "where"]) || is_group(next, "{") => {}
            Leaf("where")
                if next.is_none() || is_one_of(next, &[";", "="]) || is_group(next, "{") => {}
            Leaf(">") if out.last() == Some(&Leaf("<")) => {
                let _ = out.pop();
                opened = opened.saturating_sub(1);
                if out.last() == Some(&Leaf("for")) {
                    let _ = out.pop();
                }
            }
            Leaf("extern") if is_leaf(next, "fn") || is_group(next, "{") => {
                out.push(node);
                out.push(Leaf("\"C\""));
            }
            Leaf(text) if text.starts_with(['"', 'r']) && is_leaf(out.last(), "extern") => {
                out.push(Leaf(abi(text)));
            }
            Leaf(text) => {
                match text {
                    "return" | "break" | "continue" => {
                        leaves_block = true;
                        opened = 0;
                    }
                    "<" => opened = opened.plus(1),
                    "|" => {
                        after_operator = pipes & 1 == 0
                            && match &previous {
                                Some(Leaf("|")) => after_operator,
                                Some(Leaf("return" | "break" | "move" | "else" | "in")) | None => {
                                    false
                                }
                                Some(Leaf("?") | Group(..)) => true,
                                Some(leaf) => is_word(leaf),
                            };
                        pipes = pipes.plus(usize::from(!after_operator));
                    }
                    ">" if is_leaf(previous.as_ref(), "=") => pipes = 0,
                    _ => {}
                }
                out.push(node);
            }
            Group(_, inner) if place == Place::MacroArms && after_arrow => {
                out.push(Group("{", normalize(inner, Place::Other)));
            }
            Group(open, inner) => {
                if open == "{" {
                    after_loop = header.ends_with_block(previous.as_ref())
                        && !(is_leaf(previous.as_ref(), "loop")
                            && is_leaf(next, ";")
                            && may_break_with_value(&inner));
                }
                push_group(&mut out, open, inner, previous.as_ref(), next);
            }
        }
        if place == Place::Fields {
            shorten_field(&mut out, next_ends_field(nodes.peek()));
        }
        previous = Some(raw);
    }
    out
}

fn next_ends_field(next: Option<&Node<'_>>) -> bool {
    next.is_none() || is_leaf(next, ",")
}

fn shorten_field(out: &mut Vec<Node<'_>>, ends: bool) {
    if ends
        && let [before @ .., first, Leaf(":"), second] = out.as_slice()
        && first == second
        && is_word(first)
        && matches!(before.last(), None | Some(Leaf(",") | Group("[", _)))
    {
        out.truncate(out.len().minus(2));
    }
}

fn push_group<'a>(
    out: &mut Vec<Node<'a>>,
    open: &'a str,
    inner: Vec<Node<'a>>,
    previous: Option<&Node<'a>>,
    next: Option<&Node<'a>>,
) {
    let is_call = match previous {
        Some(Leaf(text)) => {
            matches!(*text, "!" | "?" | "fn")
                || *text == ">" && !out.ends_with(&[Leaf("="), Leaf(">")])
                || previous.is_some_and(is_word)
                    && !matches!(
                        *text,
                        "return"
                            | "in"
                            | "match"
                            | "if"
                            | "while"
                            | "break"
                            | "let"
                            | "mut"
                            | "ref"
                            | "as"
                            | "yield"
                            | "move"
                            | "else"
                            | "box"
                            | "const"
                    )
        }
        Some(Group(open, _)) => *open != "{",
        None => false,
    };
    let place = if matches!(
        out.as_slice(),
        [.., Leaf("macro_rules"), Leaf("!"), Leaf(_)] | [.., Leaf("macro"), Leaf(_)]
    ) {
        Place::MacroArms
    } else if open == "(" && !is_call {
        Place::Tuple
    } else if open == "{" {
        Place::Fields
    } else {
        Place::Other
    };
    let binds_weaker = open == "("
        && matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
        && binds_weaker_than_try(&inner);
    let closures = closures_in(&inner);
    let inner = normalize(inner, place);
    match open {
        "(" if inner.is_empty() && out.ends_with(&[Leaf("-"), Leaf(">")]) => {
            out.truncate(out.len().minus(2));
        }
        "(" if matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
            && !binds_weaker =>
        {
            out.truncate(out.len().minus(2));
            out.extend(inner);
            out.push(Leaf("?"));
        }
        "(" if matches!(previous, Some(Leaf("pub" | "impl" | "mut"))) => match inner.as_slice() {
            [Leaf("in"), Leaf("crate" | "self" | "super")] => {
                out.push(Group(open, inner.into_iter().skip(1).collect()));
            }
            [Leaf("in"), Leaf("::"), ..] => {
                let mut inner = inner;
                let _ = inner.remove(1);
                out.push(Group(open, inner));
            }
            _ => out.push(Group(open, inner)),
        },
        "(" if matches!(inner.as_slice(), [Group("(", inner)]
            if !is_call
                || is_leaf(previous, ">") && !inner.is_empty() && !inner.contains(&Leaf(","))) =>
        {
            out.extend(inner);
        }
        "(" | "{" if matches!(out.as_slice(), [.., Leaf("vec"), Leaf("!")]) => {
            out.push(Group("[", inner));
        }
        "(" if !is_call
            && matches!(inner.as_slice(), [Leaf(number), Leaf(".")] if number.starts_with(|c: char| c.is_ascii_digit())) =>
        {
            out.extend(inner);
        }
        "(" if !is_call && matches!(inner.as_slice(), [Leaf("|"), .., Leaf("."), Leaf(".")]) => {
            out.extend(inner);
        }
        "(" if matches!(previous, Some(Leaf("<" | "+" | ":")))
            && matches!(inner.as_slice(), [Leaf("?" | "for"), ..]) =>
        {
            out.extend(inner);
        }
        "{" if is_short_macro(out, &inner) => {
            out.extend(
                inner
                    .into_iter()
                    .filter(|node| !matches!(node, Leaf("=" | ">"))),
            );
        }
        "{" if is_value_position(out) && !is_one_of(next, &[".", "?"]) && unwraps(&inner) => {
            let is_arm = out.last() == Some(&Leaf(">"));
            let mut body = inner;
            let mut depth = 0;
            while let [Group("{", inner)] = body.as_slice()
                && unwraps(inner)
            {
                let inner = inner.clone();
                body = inner;
                depth = depth.plus(1);
            }
            let opens_closure = closures.get(depth).is_some_and(|opens| *opens);
            let last = body.len().saturating_sub(1);
            out.extend(opens_closure.then_some(Leaf("|")));
            out.extend(
                body.into_iter()
                    .enumerate()
                    .filter(|(index, node)| !is_arm || *index == last || *node != Leaf(","))
                    .map(|(_, node)| node),
            );
        }
        "[" => push_brackets(out, inner),
        _ => out.push(Group(open, inner)),
    }
}

fn abi(text: &str) -> &str {
    match text.trim_start_matches('r').trim_matches('#') {
        "\"\\x43\"" => "\"C\"",
        plain => plain,
    }
}

fn is_short_macro(out: &[Node<'_>], inner: &[Node<'_>]) -> bool {
    matches!(out, [.., Leaf("macro"), Leaf(_)])
        && matches!(inner, [Group("(", _), Leaf("="), Leaf(">"), Group("{", _)])
}

fn has_where(out: &[Node<'_>]) -> bool {
    let mut next = None;
    out.iter()
        .rev()
        .take_while(|node| {
            let ends_item = match node {
                Leaf(";") => true,
                Group("{", _) => !is_one_of(next, &[">", ","]),
                _ => false,
            };
            next = Some(*node);
            !ends_item
        })
        .any(|node| *node == Leaf("where"))
}

fn unwraps(block: &[Node<'_>]) -> bool {
    !block.is_empty() && !block.contains(&Leaf(";"))
}

fn is_value_position(out: &[Node<'_>]) -> bool {
    out.ends_with(&[Leaf("="), Leaf(">")]) || out.ends_with(&[Leaf("|")])
}

fn is_operator(node: &Node<'_>) -> bool {
    matches!(
        node,
        Leaf("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<" | ">" | "=" | "as" | "!")
    )
}

#[derive(Default)]
struct LoopHeader {
    blocks: usize,
    in_pattern: bool,
    generics: usize,
    closes_generics: bool,
    label: Label,
    in_cast: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Label {
    #[default]
    None,
    Name,
    Complete,
}

impl LoopHeader {
    fn word(
        &mut self,
        text: &str,
        previous: Option<&Node<'_>>,
        next: Option<&Node<'_>>,
        after_arrow: bool,
    ) {
        let starts_statement = after_arrow
            || match previous {
                None | Some(Leaf(";") | Group("{" | "[", _)) => true,
                Some(Leaf(":")) => self.label == Label::Complete,
                _ => false,
            };
        let is_label = text.starts_with('\'') && !text.ends_with('\'');
        self.label = match self.label {
            Label::Name if text == ":" => Label::Complete,
            _ if is_label && starts_statement => Label::Name,
            _ => Label::None,
        };
        let in_cast = self.in_cast;
        self.in_cast = text == "as" || in_cast && (text == "::" || is_word(&Leaf(text)));
        let closes_generics = text == ">" && self.generics > 0 && !is_leaf(previous, "-");
        self.closes_generics = closes_generics;
        match text {
            "for" | "while" | "loop" if self.blocks > 0 || starts_statement => {
                if !is_leaf(next, "<") {
                    self.blocks = self.blocks.plus(1);
                    self.in_pattern = text == "for";
                }
            }
            _ if self.blocks == 0 => {}
            "if" | "match" => self.blocks = self.blocks.plus(1),
            "let" => self.in_pattern = true,
            "in" => self.in_pattern = false,
            "=" if !is_leaf(previous, ".") => self.in_pattern = false,
            "<" if self.generics > 0
                || in_cast
                || is_leaf(previous, "::")
                || self.expects_operand(previous) && !is_leaf(previous, "<") =>
            {
                self.generics = self.generics.plus(1);
            }
            ">" if closes_generics => self.generics = self.generics.minus(1),
            _ => {}
        }
    }

    fn ends_with_block(&mut self, previous: Option<&Node<'_>>) -> bool {
        if self.blocks == 0
            || self.in_pattern
            || self.generics > 0
            || self.expects_operand(previous)
        {
            return false;
        }
        self.blocks = self.blocks.minus(1);
        self.blocks == 0
    }

    fn expects_operand(&self, previous: Option<&Node<'_>>) -> bool {
        previous.is_some_and(|node| {
            is_operator(node) && !self.closes_generics
                || matches!(
                    node,
                    Leaf(
                        "in" | "while"
                            | "if"
                            | "match"
                            | "else"
                            | "unsafe"
                            | "async"
                            | "const"
                            | "move"
                            | "return"
                            | "break"
                            | ":"
                    )
                )
        })
    }
}

fn may_break_with_value(nodes: &[Node<'_>]) -> bool {
    nodes.iter().enumerate().any(|(at, node)| {
        let rest = nodes.get(at.plus(1)..).unwrap_or_default();
        match node {
            Group(_, inner) => may_break_with_value(inner),
            Leaf("break") => {
                let value = match rest {
                    [Leaf(label), value @ ..]
                        if label.starts_with('\'') && !label.ends_with('\'') =>
                    {
                        value
                    }
                    value => value,
                };
                !matches!(value.first(), None | Some(Leaf(";" | ",")))
            }
            Leaf("if" | "while" | "match" | "return" | "in" | "try" | "r#try") => false,
            Leaf(_) => is_word(node) && matches!(rest, [Leaf("!"), Group(..), ..]),
        }
    })
}

pub(crate) fn is_loop_with_value(text: &str) -> bool {
    read(text).is_none_or(|source| may_break_with_value(&source.nodes))
}

fn binds_weaker_than_try(nodes: &[Node<'_>]) -> bool {
    let mut generics = 0_usize;
    let mut previous: Option<&Node<'_>> = None;
    for node in nodes {
        let is_weak = match node {
            Leaf("<") if generics > 0 || matches!(previous, None | Some(Leaf("::"))) => {
                generics = generics.plus(1);
                false
            }
            Leaf(">") if generics > 0 => {
                generics = generics.minus(usize::from(previous != Some(&Leaf("-"))));
                false
            }
            _ if generics > 0 => false,
            Leaf("!") => !previous.is_some_and(is_word),
            Leaf(".") => previous == Some(&Leaf(".")),
            Leaf("return" | "break" | "yield" | "yeet" | "become") => true,
            _ => is_operator(node),
        };
        if is_weak {
            return true;
        }
        previous = Some(node);
    }
    false
}

fn closures_in(block: &[Node<'_>]) -> Vec<bool> {
    let mut block = block;
    let mut found = Vec::new();
    loop {
        found.push(matches!(block, [Leaf("|"), second, ..] if *second != Leaf("|")));
        let [Group("{", inner)] = block else {
            return found;
        };
        block = inner;
    }
}

fn push_brackets<'a>(out: &mut Vec<Node<'a>>, inner: Vec<Node<'a>>) {
    if !out.ends_with(&[Leaf("#")]) {
        out.push(Group("[", inner));
        return;
    }
    let mut inner = inner;
    if let Some(name @ Leaf("r#derive")) = inner.first_mut() {
        *name = Leaf("derive");
    }
    if let [Leaf("derive"), Group("(", traits)] = inner.as_slice()
        && let [.., Group("[", earlier), Leaf("#")] = out.as_mut_slice()
        && let [Leaf("derive"), Group("(", merged)] = earlier.as_mut_slice()
    {
        if !merged.is_empty() && !traits.is_empty() {
            merged.push(Leaf(","));
        }
        merged.extend(traits.iter().cloned());
        let _ = out.pop();
        return;
    }
    out.push(Group("[", inner));
}

fn sort_items<'a>(nodes: &[Node<'a>]) -> Vec<Node<'a>> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut run: Vec<Vec<Node<'a>>> = Vec::new();
    let mut rest = nodes;
    let mut starts_item = true;
    while let Some(first) = rest.first() {
        if starts_item && let Some(length) = sortable_item(rest) {
            let (item, tail) = rest.split_at(length);
            expand_item(item, &mut run);
            rest = tail;
            continue;
        }
        flush(&mut run, &mut out);
        let length = if starts_item {
            prefix_length(rest).max(1)
        } else {
            1
        };
        let (prefix, tail) = rest.split_at(length);
        starts_item = matches!((first, prefix), (Leaf(";") | Group("{" | "[", _), [_]));
        out.extend(prefix.iter().cloned());
        rest = tail;
    }
    flush(&mut run, &mut out);
    out
}

fn flush<'a>(run: &mut Vec<Vec<Node<'a>>>, out: &mut Vec<Node<'a>>) {
    run.sort_by_cached_key(|item| format!("{item:?}"));
    run.dedup();
    for item in run.drain(..) {
        out.extend(item);
        out.push(Leaf(";"));
    }
}

fn prefix_length(nodes: &[Node<'_>]) -> usize {
    let mut length = 0;
    while let [Leaf("#"), Group("[", _), ..] = nodes.get(length..).unwrap_or_default() {
        length = length.plus(2);
    }
    if is_leaf(nodes.get(length), "pub") {
        length = length.plus(1);
        if is_group(nodes.get(length), "(") {
            length = length.plus(1);
        }
    }
    length
}

fn sortable_item(nodes: &[Node<'_>]) -> Option<usize> {
    let prefix = prefix_length(nodes);
    let (attributes, item) = nodes.split_at_checked(prefix)?;
    let is_item = matches!(
        item,
        [Leaf("use"), ..] | [Leaf("extern"), Leaf("crate"), ..] | [Leaf("mod"), _, Leaf(";"), ..]
    );
    let imports_macros = attributes
        .iter()
        .any(|node| matches!(node, Group("[", inner) if applies_macro_use(inner)));
    if !is_item || imports_macros {
        return None;
    }
    let end = item.iter().position(|node| *node == Leaf(";"))?;
    Some(prefix.plus(end).plus(1))
}

fn applies_macro_use(attribute: &[Node<'_>]) -> bool {
    match attribute {
        [Leaf("macro_use"), ..] => true,
        [Leaf("cfg_attr"), Group("(", inner)] => inner
            .split(|node| *node == Leaf(","))
            .skip(1)
            .any(applies_macro_use),
        _ => false,
    }
}

fn expand_item<'a>(nodes: &[Node<'a>], run: &mut Vec<Vec<Node<'a>>>) {
    let nodes = nodes.strip_suffix(&[Leaf(";")]).unwrap_or(nodes);
    let (prefix, item) = nodes.split_at(prefix_length(nodes));
    let prefix = normalize(prefix.to_vec(), Place::Other);
    if let [Leaf("use"), tree @ ..] = item {
        let mut path = prefix;
        path.push(Leaf("use"));
        expand_tree(path, tree, run);
    } else {
        run.push(prefix.into_iter().chain(item.iter().cloned()).collect());
    }
}

fn expand_tree<'a>(mut path: Vec<Node<'a>>, tree: &[Node<'a>], run: &mut Vec<Vec<Node<'a>>>) {
    let is_root = path.last() == Some(&Leaf("use")) && current_edition() == Edition::Edition2015;
    match tree {
        [Leaf("::"), tree @ ..] if is_root => expand_tree(path, tree, run),
        [segments @ .., Group("{", trees)] => {
            path.extend(segments.iter().cloned());
            for tree in trees.split(|node| *node == Leaf(",")) {
                if !tree.is_empty() {
                    expand_tree(path.clone(), tree, run);
                }
            }
        }
        [segments @ .., name, Leaf("as"), alias] if name == alias => {
            path.extend(segments.iter().cloned());
            path.push(name.clone());
            run.push(path);
        }
        [segments @ .., Leaf("::"), Leaf("self"), Leaf("as"), alias] => {
            path.extend(segments.iter().cloned());
            path.extend([Leaf("as"), alias.clone()]);
            run.push(path);
        }
        [Leaf("self"), Leaf("as"), alias] if path.last() == Some(&Leaf("::")) => {
            _ = path.pop();
            path.extend([Leaf("as"), alias.clone()]);
            run.push(path);
        }
        [
            segments @ ..,
            Leaf("$"),
            Leaf("crate"),
            Leaf("as"),
            Leaf("$"),
            Leaf("crate"),
        ] => {
            path.extend(segments.iter().cloned());
            path.extend([Leaf("$"), Leaf("crate")]);
            run.push(path);
        }
        _ => {
            path.extend(tree.iter().cloned());
            while path.ends_with(&[Leaf("::"), Leaf("self")]) {
                path.truncate(path.len().minus(2));
            }
            if tree != [Leaf("self")] || path.last() != Some(&Leaf("self")) {
                run.push(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::changed_token;
    use crate::Config;

    #[test]
    fn a_change_of_meaning_is_noticed() {
        for (before, after) in [
            ("fn f() { a += b; }", "fn f() { a = b; }"),
            ("fn f() { a += b; }", "fn f() { a + = b; }"),
            ("fn f() { a <= b }", "fn f() { a < = b }"),
            ("fn f() { a(b[0]) }", "fn f() { a(b[0)] }"),
            ("m!(a, {b});", "m!(a {b});"),
            ("#[a(b:)] fn f() {}", "#[a(b)] fn f() {}"),
            ("/// a\n///\n/// b\nfn f() {}", "/// a\n/// b\nfn f() {}"),
            ("/// a\nfn f() {}", "// a\nfn f() {}"),
            ("//! a\nfn f() {}", "/// a\nfn f() {}"),
            ("// a\n//\n// b\n", "// a\n// b\n"),
            ("fn f() { a::<b>((c, d)) }", "fn f() { a::<b>(c, d) }"),
            ("fn f() { a::<b>(()) }", "fn f() { a::<b>() }"),
            (
                "#[cfg_attr(a, macro_use)] mod b; mod a;",
                "mod a; #[cfg_attr(a, macro_use)] mod b;",
            ),
        ] {
            let config = Config::default();
            assert_eq!(changed_token(before, before, &config), None, "{before}");
            assert!(
                changed_token(before, after, &config).is_some(),
                "{before} became {after}"
            );
        }
    }
}
