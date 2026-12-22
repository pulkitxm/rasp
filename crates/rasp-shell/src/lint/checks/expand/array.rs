use super::super::super::context::{Context, context, split_element};
use super::super::super::flow::{NUMERIC, plain};
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{indirect, literal, param_name};
use super::flat::named_argument;
use super::{Lint, Severity, continues, mark};
use crate::ast::{Command, ParamExp, ParamPrefix, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut held = Held::new();
    let mut seen = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(call)) => evaluated(lint, id, &call.args),
            Node::Part(WordPart::Param(param)) => match context(tree, lint.shell, id) {
                Context::Quoted => {}
                Context::Element => {
                    element(lint, id, param, &mut held);
                    if split_element(tree, lint.shell, id) {
                        argument(lint, id, param, (&mut seen, &mut held));
                    }
                }
                _ => argument(lint, id, param, (&mut seen, &mut held)),
            },
            Node::Part(WordPart::Cmd(_))
                if context(tree, lint.shell, id) == Context::Element
                    && splits(tree, id, &mut held) =>
            {
                mark(
                    lint,
                    2207,
                    Severity::Warning,
                    id,
                    "This output is split into words and expanded as patterns. Use `mapfile` or `read -a`.",
                );
            }
            _ => {}
        }
    }
}

pub(super) fn alternative(param: &ParamExp) -> bool {
    param
        .exp
        .as_ref()
        .is_some_and(|exp| matches!(exp.op, Token::Plus | Token::ColPlus))
}

fn content<'a>(tree: &Tree<'a>, param: &ParamExp) -> &'a str {
    if param.short {
        return "";
    }
    let start = param.dollar.offset() as usize + 2;
    tree.text((start, param.rbrace.offset() as usize))
}

fn unquoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open: Vec<char> = Vec::new();
    let mut last = ' ';
    for c in text.chars() {
        match c {
            _ if last == '\\' => {
                if open.is_empty() {
                    out.push(c);
                }
                last = ' ';
                continue;
            }
            '{' | '(' if last == '$' => open.push(if c == '{' { '}' } else { ')' }),
            '(' if open.last() == Some(&')') => open.push(')'),
            '`' if open.last() == Some(&c) => _ = open.pop(),
            '`' => {
                open.push(c);
                out.push('$');
            }
            _ if open.last() == Some(&c) => _ = open.pop(),
            '"' | '\'' => {
                if last == '$' {
                    _ = out.pop();
                }
            }
            _ if open.is_empty() => out.push(c),
            _ => {}
        }
        last = c;
    }
    out
}

pub(in super::super) fn every_element(tree: &Tree<'_>, param: &ParamExp) -> bool {
    if param.prefix == ParamPrefix::Length {
        return false;
    }
    if param.prefix == ParamPrefix::None && param_name(param) == Some("@") {
        return true;
    }
    let text = content(tree, param);
    if text.starts_with('@') {
        return true;
    }
    text.contains('@') && text.contains('[') && unquoted(text).contains("[@]")
}

fn joined_elements(tree: &Tree<'_>, param: &ParamExp) -> bool {
    if param.prefix != ParamPrefix::None {
        return false;
    }
    let text = content(tree, param);
    if param_name(param) == Some("*") || text.starts_with('*') {
        return true;
    }
    let index = text.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    index.starts_with('[') && text.contains('*') && unquoted(index).starts_with("[*]")
}

fn evaluated(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let builtin = args.first().and_then(plain) == Some("builtin");
    let skip = usize::from(builtin);
    if args.get(skip).and_then(literal).as_deref() != Some("eval") {
        return;
    }
    let tree = lint.tree;
    for (word_id, word) in tree.words(id).skip(skip + 1) {
        let braces = brace_parts(word);
        let parts = tree
            .children(word_id)
            .zip(&word.parts)
            .enumerate()
            .filter(|(at, _)| !braces.hold(*at))
            .map(|(_, part)| part);
        for (part_id, part) in parts {
            match part {
                WordPart::Param(param) => rejoined(lint, part_id, param),
                WordPart::Double(double) if !double.dollar => {
                    for (inner, part) in tree.children(part_id).zip(&double.parts) {
                        if let WordPart::Param(param) = part {
                            rejoined(lint, inner, param);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn rejoined(lint: &mut Lint<'_, '_>, id: Id, param: &ParamExp) {
    let quotes = param.exp.as_ref().is_some_and(|exp| {
        exp.op == Token::At
            && exp
                .word
                .as_ref()
                .is_some_and(|word| plain(word) == Some("Q"))
    });
    if every_element(lint.tree, param) && !quotes {
        mark(
            lint,
            2294,
            Severity::Warning,
            id,
            "`eval` joins the elements and splits them again. Use `\"$*\"`, or run the array without `eval`.",
        );
    }
}

fn argument(
    lint: &mut Lint<'_, '_>,
    id: Id,
    param: &ParamExp,
    (seen, held): (&mut HashSet<Id>, &mut Held),
) {
    let tree = lint.tree;
    if every_element(tree, param) {
        let word = tree
            .parent(id)
            .filter(|word| matches!(tree.node(*word), Node::Word(_)));
        let braced = word.is_some_and(|word| in_braces(tree, id, word, held));
        let first = braced || word.is_none_or(|word| seen.insert(word));
        if first && !alternative(param) {
            mark(
                lint,
                2068,
                Severity::Error,
                id,
                "Quote this expansion, or the elements are split into words again.",
            );
        }
    }
    if joined_elements(tree, param) && alone(tree, id) {
        mark(
            lint,
            2048,
            Severity::Warning,
            id,
            "Use `\"$@\"` or `\"${name[@]}\"` to keep the elements apart.",
        );
    }
}

fn alone(tree: &Tree<'_>, id: Id) -> bool {
    tree.parent(id).is_some_and(|id| {
        matches!(tree.node(id), Node::Word(word) if word.parts.len() == 1)
            && !continues(tree, id)
            && !tree.parent(id).is_some_and(|id| named_argument(tree, id))
    })
}

fn element(lint: &mut Lint<'_, '_>, id: Id, param: &ParamExp, held: &mut Held) {
    let numeric = param_name(param).is_some_and(|name| NUMERIC.contains(&name));
    if param.prefix != ParamPrefix::Length
        && !numeric
        && !alternative(param)
        && !indirect(lint.tree, id, param)
        && splits(lint.tree, id, held)
    {
        mark(
            lint,
            2206,
            Severity::Warning,
            id,
            "Quote this expansion, or its value is split into several elements.",
        );
    }
}

type Held = HashMap<Id, Vec<Range<Id>>>;

fn splits(tree: &Tree<'_>, id: Id, held: &mut Held) -> bool {
    let mut word = None;
    for around in tree.ancestors(id) {
        match tree.node(around) {
            Node::Word(_) => word = Some(around),
            Node::Elem(elem) => {
                return (elem.index.is_none() || elem.value.is_none())
                    && !word.is_some_and(|word| in_braces(tree, id, word, held));
            }
            _ => {}
        }
    }
    true
}

fn in_braces(tree: &Tree<'_>, id: Id, word_id: Id, held: &mut Held) -> bool {
    let Node::Word(word) = tree.node(word_id) else {
        return false;
    };
    let held = held
        .entry(word_id)
        .or_insert_with(|| braced(tree, word_id, word));
    let at = held.partition_point(|parts| parts.end <= id);
    held.get(at).is_some_and(|parts| parts.contains(&id))
}

fn braced(tree: &Tree<'_>, word_id: Id, word: &Word) -> Vec<Range<Id>> {
    let braces = brace_parts(word);
    if braces.is_empty() {
        return Vec::new();
    }
    tree.children(word_id)
        .enumerate()
        .filter(|(at, _)| braces.hold(*at))
        .map(|(_, part)| part..tree.after(part))
        .collect()
}

#[derive(Default)]
pub(super) struct Braces {
    held: Vec<bool>,
    edges: Vec<bool>,
}

impl Braces {
    pub(super) const fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub(super) fn hold(&self, at: usize) -> bool {
        self.held.get(at).copied().unwrap_or_default()
    }

    pub(super) fn end_at(&self, at: usize) -> bool {
        self.edges.get(at).copied().unwrap_or_default()
    }
}

pub(super) fn brace_parts(word: &Word) -> Braces {
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut separators = 0;
    let mut outer: Vec<(usize, usize)> = Vec::new();
    let mut edges = Vec::new();
    for (at, part) in word.parts.iter().enumerate() {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        let mut last = ' ';
        for c in lit.value.chars() {
            if last == '\\' {
                last = ' ';
                continue;
            }
            match c {
                '{' => open.push((at, separators)),
                ',' => separators += 1,
                '.' if last == '.' => separators += 1,
                '}' => {
                    if let Some((from, before)) = open.pop()
                        && separators > before
                    {
                        while outer.pop_if(|(start, _)| *start >= from).is_some() {}
                        outer.push((from, at));
                        edges.extend([from, at]);
                    }
                }
                _ => {}
            }
            last = c;
        }
    }
    marked(word.parts.len(), &outer, &edges)
}

fn marked(count: usize, outer: &[(usize, usize)], edges: &[usize]) -> Braces {
    if outer.is_empty() {
        return Braces::default();
    }
    let mut braces = Braces {
        held: vec![false; count],
        edges: vec![false; count],
    };
    for (from, to) in outer {
        if let Some(held) = braces.held.get_mut(*from..=*to) {
            held.fill(true);
        }
    }
    for at in edges {
        if let Some(edge) = braces.edges.get_mut(*at) {
            *edge = true;
        }
    }
    braces
}
