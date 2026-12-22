use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::element_line_breaks::{arguments_with_pairs, heredocs};
use crate::kind::Kind;
use crate::source::RubyStr;

#[must_use]
pub fn is_compact_array_enforced(cx: &Cx<'_>) -> bool {
    cx.all
        .for_enabled_cop("Layout/SpaceInsideArrayLiteralBrackets")
        .str("EnforcedStyle")
        == Some("compact")
}

#[derive(Debug, Default)]
pub struct LineBreakable {
    breakable_children: HashMap<u32, bool>,
}

impl LineBreakable {
    pub fn breakable_node<'a>(
        &mut self,
        cx: &Cx<'a>,
        node: Node<'a>,
        max: usize,
    ) -> Option<Node<'a>> {
        let line = node.first_line();
        if cx.line(line).char_len() <= max || is_chained_to_heredoc(node) {
            return None;
        }
        let elements = elements(node);
        if !is_breakable(node, &elements)
            || cx.is_line_with_comment(line)
            || is_on_multiple_lines(node)
            || is_inside_breakable_on_same_line(node)
            || self.is_inside_breakable_on_multiple_lines(node)
        {
            return None;
        }
        first_element_over_limit(node, &elements, max)
    }

    fn is_inside_breakable_on_multiple_lines(&mut self, node: Node<'_>) -> bool {
        node.ancestors()
            .filter(|ancestor| is_collection(*ancestor))
            .find_map(|ancestor| {
                if let Some(&known) = self.breakable_children.get(&ancestor.id()) {
                    return Some(known);
                }
                let elements = elements(ancestor);
                is_breakable(ancestor, &elements).then(|| {
                    let result = shares_a_line(&elements);
                    self.breakable_children.insert(ancestor.id(), result);
                    result
                })
            })
            .unwrap_or(false)
    }
}

fn is_collection(node: Node<'_>) -> bool {
    node.is_call() || node.is_any(&[Kind::Array, Kind::Hash])
}

fn elements<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    if node.is_call() {
        arguments_with_pairs(node)
    } else if node.is_any_def() {
        node.arguments()
    } else {
        node.child_nodes().collect()
    }
}

fn is_breakable(node: Node<'_>, elements: &[Node<'_>]) -> bool {
    elements.len() >= 2 && (!node.is(Kind::Hash) || node.loc_begin().is_some())
}

fn is_on_multiple_lines(node: Node<'_>) -> bool {
    if node.is_any_def() {
        node.last_argument()
            .is_some_and(|last| last.last_line() != node.first_line())
    } else {
        node.is_multiline()
    }
}

fn is_inside_breakable_on_same_line(node: Node<'_>) -> bool {
    let line = node.first_line();
    node.ancestors()
        .take_while(|ancestor| ancestor.first_line() == line)
        .any(|ancestor| is_collection(ancestor) && is_breakable(ancestor, &elements(ancestor)))
}

fn shares_a_line(elements: &[Node<'_>]) -> bool {
    if let (Some(first), Some(last)) = (elements.first(), elements.last())
        && first.first_line() == last.last_line()
    {
        return false;
    }
    elements
        .windows(2)
        .any(|pair| pair[0].last_line() >= pair[1].first_line())
}

fn is_chained_to_heredoc(node: Node<'_>) -> bool {
    node.is_call()
        && std::iter::successors(node.receiver(), |receiver| receiver.receiver())
            .any(|receiver| receiver.is_any_str() && receiver.is_heredoc())
}

fn is_first_element_movable(node: Node<'_>) -> bool {
    if node.is_any_def() {
        return node
            .args_node()
            .is_some_and(|args| args.loc_begin().is_some());
    }
    !node.is_call()
        || node.is_parenthesized()
        || node.first_argument().is_some_and(Node::is_heredoc)
}

fn first_element_over_limit<'a>(
    node: Node<'a>,
    elements: &[Node<'a>],
    max: usize,
) -> Option<Node<'a>> {
    let line = node.first_line();
    let elements = &elements[usize::from(!is_first_element_movable(node))..];
    let mut index = elements
        .iter()
        .take_while(|element| element.column() <= max && element.first_line() == line)
        .count();
    if let Some(heredoc) = first_heredoc_position(node) {
        let last_safe = elements
            .iter()
            .rposition(|element| element.begin_pos() <= heredoc)?;
        if last_safe == 0 && elements[0].end_pos() > heredoc {
            return None;
        }
        index = index.min(last_safe + 1);
    }
    elements.get(index.saturating_sub(1)).copied()
}

fn first_heredoc_position(node: Node<'_>) -> Option<usize> {
    if node.is_any_def() {
        return None;
    }
    let children = if node.is_call() {
        node.arguments()
    } else {
        node.child_nodes().collect()
    };
    children
        .into_iter()
        .find_map(|child| heredocs(child).next())
        .map(Node::begin_pos)
}
