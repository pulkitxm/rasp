use super::exploration::{is_assertion, is_test_class, test_cases};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(MultipleAssertions),
    ..CopDef::new("Minitest/MultipleAssertions")
};

struct MultipleAssertions;

fn count(node: Option<Node<'_>>) -> i64 {
    node.map_or(0, |node| count_within(node) + i64::from(is_assertion(node)))
}

fn count_in_branches(node: Node<'_>) -> i64 {
    node.branches().into_iter().map(count).max().unwrap_or(0)
}

fn count_within(node: Node<'_>) -> i64 {
    match node.kind() {
        Kind::If | Kind::Case | Kind::CaseMatch => count_in_branches(node),
        Kind::Rescue => count(node.body()) + count_in_branches(node),
        Kind::Masgn => node.last_child().node().map_or(0, count_in_values),
        kind if kind.is_any_block() => count(node.body()),
        kind if kind.is_assignment() => node.expression().map_or(0, count_within),
        _ => node.child_nodes().map(|child| count(Some(child))).sum(),
    }
}

fn count_in_values(values: Node<'_>) -> i64 {
    match values.kind() {
        Kind::Array => values.child_nodes().map(count_within).sum(),
        Kind::Send => i64::from(is_assertion(values)),
        _ => 0,
    }
}

impl<'a> Cop<'a> for MultipleAssertions {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_test_class(node) {
            return;
        }
        let most = cx.config.int("Max").unwrap_or(3);
        for test_case in test_cases(node) {
            let total = count(test_case.body());
            if total > most {
                let message = format!("Test case has too many assertions [{total}/{most}].");
                cx.offense(test_case, message);
            }
        }
    }
}
