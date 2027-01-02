use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::first_element_line_break::is_final_element_ignored;
use crate::kind::Kind;

#[must_use]
pub fn arguments_with_pairs<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    let mut arguments = node.arguments();
    if let Some(last) = arguments.pop_if(|last| last.is(Kind::Hash) && !last.is_braces()) {
        arguments.extend(last.child_nodes());
    }
    arguments
}

pub fn heredocs<'a>(node: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    node.each_node()
        .filter(|child| child.is_any_str() && child.is_heredoc())
}

pub fn check_line_breaks<'a>(cx: &Cx<'a>, children: &[Node<'a>], message: &str) {
    let (Some(first), Some(last)) = (children.first(), children.last()) else {
        return;
    };
    let end = if is_final_element_ignored(cx) {
        last.first_line()
    } else {
        last.last_line()
    };
    if first.first_line() == end {
        return;
    }
    let mut last_seen_line = 0;
    let mut heredoc_lines = FxHashSet::default();
    for &child in children {
        if last_seen_line < child.first_line() {
            last_seen_line = child.last_line();
        } else if !heredoc_lines.contains(&child.first_line()) {
            cx.add(child, message, |fix| fix.insert_before(child, "\n"));
        }
        heredoc_lines.extend(heredocs(child).map(Node::first_line));
    }
}
