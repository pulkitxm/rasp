use super::last_match::LastMatch;
use super::preference::{Preference, is_movable};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

pub(super) struct OperatorRule {
    pub(super) preferred: &'static str,
    pub(super) last_match: LastMatch,
}

const MATCHES: &[&str] = &["=~", "!~"];
fn has_a_better_form(node: Node<'_>, operator: &str, cx: &Cx<'_>) -> bool {
    operator == "==" && node.is_method("assert") && cx.all.cop_enabled("Minitest/AssertEqual")
}

const SETS_LAST_MATCH: &[&str] = &["=~", "!~", "==="];

impl OperatorRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let arguments = node.arguments();
        let (call, last) = (*arguments.first()?, *arguments.last()?);
        if !call.is_dispatch() || !call.is_binary_operation() || call.is_method("[]") {
            return None;
        }
        let (left, operator, right) = (call.receiver()?, call.method_name(), call.node(2)?);
        let mut preferred = format!("{}, :{operator}, {}", left.source(), right.source());
        if arguments.len() == 2 {
            preferred.push_str(", ");
            preferred.push_str(last.source());
        }
        Preference {
            method: self.preferred,
            replaced: call.range().join(last.range()),
            arguments: preferred,
            message: None,
            is_equivalent: call.is(Kind::Send)
                && call.child_count() == 3
                && is_movable(right, arguments.get(1).copied())
                && arguments.len() <= 2
                && !(cx.keeps_code()
                    && (SETS_LAST_MATCH.contains(&operator)
                        || has_a_better_form(node, operator, cx)))
                && !(MATCHES.contains(&operator) && self.last_match.is_read_after(node, cx)),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for OperatorRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
