use super::super::super::context::{Context, context};
use super::super::super::flow::{NUMERIC, plain};
use super::super::super::tree::{Id, Tree};
use super::super::super::words::{literal, param_name};
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, Command, ParamExp, ParamPrefix, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;
use std::collections::HashMap;
use std::ops::Range;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let mut held = Held::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(call)) => evaluated(lint, id, &call.args),
            Node::Part(WordPart::Param(param)) => match context(tree, lint.shell, id) {
                Context::Quoted => {}
                Context::Element => element(lint, id, param, &mut held),
                _ => argument(lint, id, param),
            },
            Node::Part(WordPart::Cmd(_))
                if context(tree, lint.shell, id) == Context::Element
                    && splits(tree, id, &mut held) =>
            {
                lint.at(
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

const fn subscript(param: &ParamExp) -> Option<&str> {
    match &param.index {
        Some(ArithmExpr::Word(word)) => plain(word),
        _ => None,
    }
}

pub(in super::super) fn every_element(param: &ParamExp) -> bool {
    match param.prefix {
        ParamPrefix::None => param_name(param) == Some("@") || subscript(param) == Some("@"),
        ParamPrefix::Excl => subscript(param) == Some("@"),
        _ => false,
    }
}

pub(super) fn joined_elements(param: &ParamExp) -> bool {
    param.prefix == ParamPrefix::None
        && (param_name(param) == Some("*") || subscript(param) == Some("*"))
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
    if every_element(param) && !quotes {
        lint.at(
            2294,
            Severity::Warning,
            id,
            "`eval` joins the elements and splits them again. Use `\"$*\"`, or run the array without `eval`.",
        );
    }
}

fn argument(lint: &mut Lint<'_, '_>, id: Id, param: &ParamExp) {
    if every_element(param) && !alternative(param) {
        lint.at(
            2068,
            Severity::Error,
            id,
            "Quote this expansion, or the elements are split into words again.",
        );
    }
    if joined_elements(param) && alone(lint.tree, id) {
        lint.at(
            2048,
            Severity::Warning,
            id,
            "Use `\"$@\"` or `\"${name[@]}\"` to keep the elements apart.",
        );
    }
}

fn alone(tree: &Tree<'_>, id: Id) -> bool {
    tree.parent(id)
        .is_some_and(|id| matches!(tree.node(id), Node::Word(word) if word.parts.len() == 1))
}

fn element(lint: &mut Lint<'_, '_>, id: Id, param: &ParamExp, held: &mut Held) {
    let numeric = param_name(param).is_some_and(|name| NUMERIC.contains(&name));
    if param.prefix != ParamPrefix::Length
        && !numeric
        && !alternative(param)
        && splits(lint.tree, id, held)
    {
        lint.at(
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
            Node::Word(found) => word = Some((around, found)),
            Node::Elem(elem) => {
                let Some((word_id, word)) = word else {
                    return elem.index.is_none();
                };
                let held = held
                    .entry(word_id)
                    .or_insert_with(|| braced(tree, word_id, word));
                let at = held.partition_point(|parts| parts.end <= id);
                return elem.index.is_none()
                    && !held.get(at).is_some_and(|parts| parts.contains(&id));
            }
            _ => {}
        }
    }
    true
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
