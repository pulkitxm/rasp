use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(MultilineTernaryOperator),
    ..CopDef::new("Style/MultilineTernaryOperator")
};

struct MultilineTernaryOperator;

fn is_single_line_enforced(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        Kind::Defined => !parent.is_parenthesized(),
        Kind::Send => !parent.is_assignment_method(),
        Kind::Return | Kind::Break | Kind::Next | Kind::Csend | Kind::Super | Kind::Yield => true,
        _ => false,
    })
}

fn is_heredoc_ending_after(heredoc: Node<'_>, node: Node<'_>) -> bool {
    heredoc
        .loc(LocKey::HeredocEnd)
        .is_some_and(|end| end.end_pos() > node.end_pos())
}

fn is_heredoc_outside_branch(node: Node<'_>, is_single_line: bool) -> bool {
    node.child_nodes().any(|branch| {
        branch.each_node().any(|heredoc| {
            is_heredoc_ending_after(heredoc, branch)
                && !(is_single_line && is_heredoc_ending_after(heredoc, node))
        })
    })
}

fn is_outer_heredoc_inside<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let range = node.range();
    cx.root.into_iter().flat_map(Node::each_node).any(|string| {
        string
            .loc(LocKey::HeredocBody)
            .is_some_and(|body| range.overlaps(body) && !range.contains(string.range()))
    })
}

fn replacement(node: Node<'_>, is_single_line: bool) -> String {
    let [condition, first, second] =
        [0, 1, 2].map(|index| node.node(index).map_or("", Node::source));
    if is_single_line {
        format!("{condition} ? {first} : {second}")
    } else {
        format!("if {condition}\n  {first}\nelse\n  {second}\nend")
    }
}

fn comments_in_condition<'a>(cx: &Cx<'a>, node: Node<'a>) -> String {
    let end = node.else_branch().map_or(0, Node::first_line);
    cx.comments_in_lines(node.first_line(), end.saturating_sub(1))
        .into_iter()
        .map(|comment| format!("{}\n", comment.text()))
        .collect()
}

impl<'a> Cop<'a> for MultilineTernaryOperator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_ternary() || !node.is_multiline() {
            return;
        }
        let is_single_line = is_single_line_enforced(node);
        let replacement = replacement(node, is_single_line);
        if is_heredoc_outside_branch(node, is_single_line)
            || is_outer_heredoc_inside(cx, node)
            || node.source() == replacement
        {
            return;
        }
        let advice = if is_single_line {
            "single-line"
        } else {
            "`if` or `unless`"
        };
        let message = format!("Avoid multi-line ternary operators, use {advice} instead.");
        cx.add(node, message, |fix| {
            if cx.is_part_of_ignored_node(node) {
                return;
            }
            fix.replace(node, &replacement);
            if let Some(parent) = node.parent() {
                fix.insert_before(parent, comments_in_condition(cx, node));
            }
            cx.ignore_node(node);
        });
    }
}
