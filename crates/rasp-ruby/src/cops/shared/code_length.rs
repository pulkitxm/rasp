use std::collections::HashSet;

use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::{is_comment_line, signed};

fn is_class_like(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Class, Kind::Module])
}

fn lines_of(node: Node<'_>) -> std::ops::RangeInclusive<usize> {
    node.first_line()..=node.last_line()
}

fn extract_body(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        Kind::Casgn => node.expression().and_then(extract_body),
        Kind::Sclass | Kind::Block | Kind::Numblock | Kind::Itblock | Kind::Def | Kind::Defs => {
            node.body()
        }
        _ => Some(node),
    }
}

fn omitted_lines(node: Node<'_>) -> usize {
    let Some(parent) = node
        .parent()
        .filter(|p| p.is_call() && p.is_parenthesized() && p.arguments().len() <= 1)
    else {
        return 0;
    };
    let opens_before = parent
        .loc_begin()
        .is_some_and(|begin| begin.end_pos() != node.begin_pos());
    let closes_after = parent
        .loc_end()
        .is_some_and(|end| end.begin_pos() != node.end_pos());
    usize::from(opens_before) + usize::from(closes_after)
}

struct CodeLength<'a, 'c> {
    cx: &'c Cx<'a>,
    count_comments: bool,
    foldable: Vec<Kind>,
}

impl<'a> CodeLength<'a, '_> {
    fn is_relevant(&self, line: &str) -> bool {
        !line.is_blank() && (self.count_comments || !is_comment_line(line))
    }

    fn count<'l>(&self, lines: impl Iterator<Item = &'l str>) -> usize {
        lines.filter(|line| self.is_relevant(line)).count()
    }

    fn class_length(&self, node: Node<'a>) -> usize {
        if node.body().is_some_and(is_class_like) {
            return 0;
        }
        let inner: HashSet<usize> = node
            .descendants_of(&[Kind::Class, Kind::Module])
            .flat_map(lines_of)
            .collect();
        self.count(
            (node.first_line() + 1..node.last_line())
                .filter(|line| !inner.contains(line))
                .map(|line| self.cx.line(line + 1)),
        )
    }

    fn length(&self, node: Node<'a>) -> usize {
        if is_class_like(node) {
            return self.class_length(node);
        }
        if let Some(body) = node.loc(LocKey::HeredocBody) {
            return self.count(body.source().split_inclusive('\n')) + 2;
        }
        let Some(body) = extract_body(node) else {
            return 0;
        };
        let has_heredoc = body
            .descendants_of(&[Kind::Str, Kind::Dstr])
            .any(Node::is_heredoc);
        if !has_heredoc {
            return self.count(body.source().split_inclusive('\n'));
        }
        let last_line = body
            .descendants()
            .filter(|node| node.expr().is_some())
            .map(|node| {
                node.loc(LocKey::HeredocEnd)
                    .map_or_else(|| node.last_line(), |end| end.line())
            })
            .max();
        self.count((body.first_line()..=last_line.unwrap_or(0)).map(|line| self.cx.line(line)))
    }

    fn fold(&self, node: Node<'a>, length: &mut i64) {
        for child in node.child_nodes().filter(|child| !is_class_like(*child)) {
            if !child.is_any(&self.foldable) {
                self.fold(child, length);
            } else if !child.is_any_str() || child.is_heredoc() {
                *length += 1 - signed(self.length(child));
                if child.is(Kind::Hash) && !child.is_braces() {
                    *length -= signed(omitted_lines(child));
                }
            }
        }
    }
}

fn foldable_kinds(cx: &Cx<'_>) -> Option<Vec<Kind>> {
    let mut kinds = Vec::new();
    for name in cx.config.strings("CountAsOne") {
        kinds.extend_from_slice(match name.as_str() {
            "array" => &[Kind::Array][..],
            "hash" => &[Kind::Hash],
            "heredoc" => &[Kind::Str, Kind::Dstr],
            "method_call" => &[Kind::Send, Kind::Csend],
            _ => return None,
        });
    }
    Some(kinds)
}

pub fn check_code_length<'a>(cx: &Cx<'a>, node: Node<'a>, label: &str) {
    let Some(max) = cx.config.int("Max") else {
        cx.abort();
        return;
    };
    if signed(node.line_count()) <= max {
        return;
    }
    let Some(foldable) = foldable_kinds(cx) else {
        cx.abort();
        return;
    };
    let calculator = CodeLength {
        cx,
        count_comments: cx.config.truthy("CountComments"),
        foldable,
    };
    let mut length = signed(calculator.length(node));
    calculator.fold(node, &mut length);
    if length <= max {
        return;
    }
    let range = if node.is(Kind::Casgn) {
        node.loc_name()
    } else {
        node.expr()
    };
    if let Some(range) = range {
        cx.offense(
            range,
            format!("{label} has too many lines. [{length}/{max}]"),
        );
    }
}
