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
    for (kind, literal) in tokens(rest) {
        match kind {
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
        *known.entry(word).or_default() += 1;
    }
    before.retain(|word| match known.get_mut(word.as_str()) {
        Some(0) | None => true,
        Some(count) => {
            *count -= usize::from(!allowed.comment_code);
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
        .map_or(0, |last| last + 1);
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
    Other,
}

fn normalize<'a>(nodes: Vec<Node<'a>>, place: Place) -> Vec<Node<'a>> {
    let may_be_tuple = place == Place::Tuple;
    let nodes = sort_items(nodes);
    let has_arms = nodes.windows(2).any(|pair| pair == [Leaf("="), Leaf(">")]);
    let mut out: Vec<Node<'a>> = Vec::with_capacity(nodes.len());
    let mut leaves_block = false;
    let mut nodes = nodes.into_iter().peekable();
    let mut previous: Option<Node<'a>> = None;
    let mut pipes = 0_usize;
    let mut is_operator = false;
    while let Some(node) = nodes.next() {
        let next = nodes.peek();
        let after_arrow = out.ends_with(&[Leaf("="), Leaf(">")]);
        let raw = match &node {
            Leaf(text) => Leaf(text),
            Group(open, _) => Group(open, Vec::new()),
        };
        match node {
            Leaf(",") => {
                leaves_block = leaves_block && is_inside_generics(&out);
                let ends_list = is_one_of(next, &[">", "=", ";"])
                    || is_leaf(next, "|") && pipes & 1 == 1
                    || is_group(next, "{") && has_where(&out)
                    || next.is_none() && out == [Leaf("."), Leaf(".")];
                if !(has_arms
                    || ends_list
                    || next.is_none() && !(may_be_tuple && !out.contains(&node)))
                {
                    out.push(node);
                }
            }
            Leaf(";") => {
                let redundant = next.is_none() && (leaves_block || has_arms) || ends_loop(&out);
                leaves_block = false;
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
                pipes += 1;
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
                leaves_block |= matches!(text, "return" | "break" | "continue");
                match text {
                    "|" => {
                        is_operator = pipes & 1 == 0
                            && match &previous {
                                Some(Leaf("|")) => is_operator,
                                Some(Leaf("return" | "break" | "move" | "else" | "in")) | None => {
                                    false
                                }
                                Some(Leaf("?")) | Some(Group(..)) => true,
                                Some(leaf) => is_word(leaf),
                            };
                        pipes += usize::from(!is_operator);
                    }
                    ">" if is_leaf(previous.as_ref(), "=") => pipes = 0,
                    _ => {}
                }
                out.push(node);
            }
            Group(_, inner) if place == Place::MacroArms && after_arrow => {
                out.push(Group("{", normalize(inner, Place::Other)));
            }
            Group(open, inner) => push_group(&mut out, open, inner, previous.as_ref(), next),
        }
        shorten_field(&mut out, next_ends_field(nodes.peek()));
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
        out.truncate(out.len() - 2);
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
            matches!(*text, "!" | "?" | ">" | "fn")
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
    } else {
        Place::Other
    };
    let inner = normalize(inner, place);
    match open {
        "(" if inner.is_empty() && out.ends_with(&[Leaf("-"), Leaf(">")]) => {
            out.truncate(out.len() - 2);
        }
        "(" if matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
            && inner.iter().all(|node| !is_operator(node)) =>
        {
            out.truncate(out.len() - 2);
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
            while let [Group("{", inner)] = body.as_slice()
                && unwraps(inner)
            {
                body = inner.clone();
            }
            let last = body.len().saturating_sub(1);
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
    out.iter()
        .rev()
        .take_while(|node| !matches!(node, Leaf(";") | Group("{", _)))
        .any(|node| *node == Leaf("where"))
}

fn is_inside_generics(out: &[Node<'_>]) -> bool {
    out.iter()
        .rev()
        .take_while(|node| !matches!(node, Leaf("return" | "break" | "continue")))
        .any(|node| *node == Leaf("<"))
}

fn ends_loop(out: &[Node<'_>]) -> bool {
    matches!(out.last(), Some(Group("{", _)))
        && out
            .iter()
            .rev()
            .take_while(|node| **node != Leaf(";"))
            .any(|node| matches!(node, Leaf("for" | "while" | "loop")))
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

fn sort_items(nodes: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut run: Vec<Vec<Node<'_>>> = Vec::new();
    let mut rest = nodes.as_slice();
    let mut starts_item = true;
    while let Some(first) = rest.first() {
        if starts_item && let Some(length) = sortable_item(rest) {
            let (item, tail) = rest.split_at(length);
            expand_item(item, &mut run);
            rest = tail;
            continue;
        }
        flush(&mut run, &mut out);
        starts_item = matches!(first, Leaf(";") | Group("{" | "[", _));
        out.push(first.clone());
        rest = rest.get(1..).unwrap_or_default();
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
        length += 2;
    }
    if is_leaf(nodes.get(length), "pub") {
        length += 1;
        if is_group(nodes.get(length), "(") {
            length += 1;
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
    Some(prefix + end + 1)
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
                path.truncate(path.len() - 2);
            }
            if tree != [Leaf("self")] || path.last() != Some(&Leaf("self")) {
                run.push(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{changed_token, tokens};
    use crate::Config;
    use crate::syntax::lexer::TokenKind;

    #[test]
    #[ignore]
    fn explore() {
        let config = Config::default();
        let mut escaped: std::collections::BTreeMap<String, (usize, String)> = Default::default();
        let mut total = 0;
        let list = std::fs::read_to_string(std::env::var("FILES").unwrap()).unwrap();
        for file in list.lines() {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            if text.len() > 60_000 || text.starts_with("#!") {
                continue;
            }
            if changed_token(&text, &text, &config).is_some() {
                println!("SELF {file}");
                continue;
            }
            let parts: Vec<(TokenKind, &str)> = tokens(&text).collect();
            let real: Vec<usize> = (0..parts.len())
                .filter(|i| parts[*i].0 != TokenKind::Whitespace)
                .collect();
            let mut seed = 7_usize + text.len();
            for _ in 0..60 {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if real.len() < 3 {
                    break;
                }
                let k = (seed >> 33) % (real.len() - 1);
                let (i, j) = (real[k], real[k + 1]);
                let is_c = |i: usize| {
                    matches!(
                        parts[i].0,
                        TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
                    )
                };
                for how in ["delete", "double", "swap"] {
                    let mut out = String::new();
                    if (is_c(i) || is_c(j)) && how != "delete" {
                        continue;
                    }
                    for (n, (_, t)) in parts.iter().enumerate() {
                        match how {
                            "delete" if n == i => out.push(' '),
                            "double" if n == i => {
                                out.push_str(t);
                                out.push(' ');
                                out.push_str(t);
                            }
                            "swap" if n == i => out.push_str(parts[j].1),
                            "swap" if n == j => out.push_str(parts[i].1),
                            _ => out.push_str(t),
                        }
                    }
                    if how == "swap" && parts[i].1 == parts[j].1 {
                        continue;
                    }
                    total += 1;
                    if changed_token(&text, &out, &config).is_none() {
                        let t = |n: Option<&usize>| {
                            n.map_or("", |n| parts[*n].1)
                                .chars()
                                .take(12)
                                .collect::<String>()
                        };
                        let short = |s: String| {
                            if s.starts_with(|c: char| c.is_alphabetic())
                                && !["pub", "use", "where", "for", "return", "extern", "mod"]
                                    .contains(&s.as_str())
                            {
                                "id".to_owned()
                            } else {
                                s
                            }
                        };
                        let key = format!(
                            "{how} [{}] {} {}",
                            short(t(k.checked_sub(1).and_then(|k| real.get(k)))),
                            short(t(Some(&i))),
                            short(t(Some(&j)))
                        );
                        let start: usize = parts[..i].iter().map(|p| p.1.len()).sum();
                        let e = escaped.entry(key).or_insert_with(|| {
                            (
                                0,
                                text.get(start.saturating_sub(50)..start + 40)
                                    .unwrap_or("")
                                    .replace('\n', "~"),
                            )
                        });
                        e.0 += 1;
                    }
                }
            }
        }
        let mut list: Vec<_> = escaped.into_iter().collect();
        list.sort_by_key(|e| std::cmp::Reverse(e.1.0));
        println!(
            "{total} mutations, {} escaped",
            list.iter().map(|e| e.1.0).sum::<usize>()
        );
        for (key, (count, example)) in list.iter().take(150) {
            println!("{count:5} {key:40} {example}");
        }
    }
}
