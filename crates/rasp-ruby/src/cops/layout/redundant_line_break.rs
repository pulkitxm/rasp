use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use rustc_hash::FxHashMap;

use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::cops::shared::single_line::{is_suitable_as_single_line, is_too_long, to_single_line};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Lvasgn,
        Kind::AndAsgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    autocorrect: true,
    make: |_| {
        Box::new(RedundantLineBreak {
            reparse: Reparse::new(hide_line_numbers, fold_strings),
            offense_lines: BTreeMap::new(),
            checked: FxHashMap::default(),
        })
    },
    ..CopDef::new("Layout/RedundantLineBreak")
};

crate::regexes! {
    LINE_NUMBER = r"\b__LINE__\b";
}

struct RedundantLineBreak<'a> {
    reparse: Reparse<'a>,
    offense_lines: BTreeMap<usize, usize>,
    checked: FxHashMap<u32, bool>,
}

fn hide_line_numbers(source: &str) -> String {
    if source.contains("__LINE__") {
        LINE_NUMBER.replace_all(source, |_| "__LINE0__".to_owned())
    } else {
        source.to_owned()
    }
}

fn plain_text<'r, 't>(tree: &'r Tree<'t>) -> Option<&'r Cow<'t, [u8]>> {
    match tree {
        Tree::Node(Kind::Str, children) => match children.as_slice() {
            [Tree::Str(text)] => Some(text),
            _ => None,
        },
        _ => None,
    }
}

fn is_concatenation(kind: Kind, children: &[Tree<'_>]) -> bool {
    kind == Kind::Send
        && matches!(children.get(1), Some(Tree::Leaf(Child::Sym("+"))))
        && children.iter().enumerate().all(|(index, part)| {
            index == 1 || matches!(part, Tree::Node(Kind::Str | Kind::Dstr, _))
        })
}

fn fold_strings(kind: Kind, mut children: Vec<Tree<'_>>) -> Tree<'_> {
    if is_concatenation(kind, &children) {
        children.remove(1);
    } else if kind != Kind::Dstr {
        return Tree::Node(kind, children);
    }
    let mut merged: Vec<Tree<'_>> = Vec::new();
    for part in children.into_iter().flat_map(|part| match part {
        Tree::Node(Kind::Dstr, parts) => parts,
        other => vec![other],
    }) {
        let joined = merged
            .last()
            .and_then(plain_text)
            .zip(plain_text(&part))
            .map(|(left, right)| [&**left, &**right].concat());
        if let Some(joined) = joined {
            merged.pop();
            merged.push(Tree::Node(Kind::Str, vec![Tree::Str(joined.into())]));
        } else {
            merged.push(part);
        }
    }
    if merged.len() == 1 && matches!(merged[0], Tree::Node(Kind::Str, _)) {
        merged.remove(0)
    } else {
        Tree::Node(Kind::Dstr, merged)
    }
}

fn is_convertible_block(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.send_node() == Some(node))
        && (node.is_parenthesized() || !node.has_arguments())
}

fn whole_expression<'a>(mut node: Node<'a>) -> Node<'a> {
    while let Some(parent) = node.parent()
        && (parent.is_any(&[Kind::Send, Kind::And, Kind::Or]) || is_convertible_block(node))
    {
        node = parent;
    }
    node
}

fn is_chained_index_access(node: Node<'_>) -> bool {
    let is_index = |node: Node<'_>| node.is(Kind::Send) && node.is_method("[]");
    is_index(node) && node.receiver().is_some_and(is_index)
}

fn is_single_line_block_chain(block: Node<'_>) -> bool {
    block.is_single_line()
        && block
            .parent()
            .is_some_and(|parent| parent.is_call() && parent.loc_dot().is_some())
}

fn is_left_alone(node: Node<'_>, cx: &Cx<'_>) -> bool {
    let has_block = |matches: fn(Node<'_>) -> bool| {
        node.descendants()
            .any(|child| child.is_any_block() && matches(child))
    };
    (cx.all.cop_enabled("Layout/SingleLineBlockChain") && has_block(is_single_line_block_chain))
        || (!cx.config.truthy("InspectBlocks")
            && (node.is_any_block() || has_block(|block| block.is_multiline())))
}

fn is_offense(node: Node<'_>, cx: &Cx<'_>) -> bool {
    if !node.is_multiline() || !is_suitable_as_single_line(cx, node) {
        return false;
    }
    if node.kind().is_operator_keyword() {
        return node
            .loc_operator()
            .is_some_and(|operator| cx.line(operator.line()).ends_with('\\'));
    }
    !is_chained_index_access(node) && !is_left_alone(node, cx)
}

impl<'a> RedundantLineBreak<'a> {
    fn check(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_offense = *self
            .checked
            .entry(node.id())
            .or_insert_with(|| is_offense(node, cx));
        if !is_offense || cx.is_part_of_ignored_node(node) {
            return;
        }
        let lines = self.joined_lines(node);
        if is_too_long(cx, lines.clone()) {
            return;
        }
        let joined = to_single_line(node.source());
        let joined = joined.strip_ws();
        if !self
            .reparse
            .is_equivalent(cx, node.range(), |fix| fix.replace(node, joined))
        {
            return;
        }
        cx.add(node, "Redundant line break detected.", |fix| {
            fix.replace(node, joined);
        });
        cx.ignore_node(node);
        while let Some((&start, _)) = self.offense_lines.range(lines.clone()).next() {
            self.offense_lines.remove(&start);
        }
        self.offense_lines.insert(*lines.start(), *lines.end());
    }

    fn joined_lines(&self, node: Node<'a>) -> RangeInclusive<usize> {
        let (first, last) = (node.first_line(), node.last_line());
        self.offense_lines
            .range(..=last)
            .rev()
            .take_while(|&(_, &end)| first <= end)
            .fold(first..=last, |lines, (&start, &end)| {
                *lines.start().min(&start)..=*lines.end().max(&end)
            })
    }
}

impl<'a> Cop<'a> for RedundantLineBreak<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_call() {
            self.check(whole_expression(node), cx);
        } else if !(node.is(Kind::Lvasgn) && cx.src.text.ends_with("%\n\n")) {
            self.check(node, cx);
        }
    }
}
