use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::flow::{is_every_branch, is_terminating_call};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Block,
    ],
    after: &[Kind::Block],
    make: |_| Box::new(UnreachableCode::default()),
    ..CopDef::new("Lint/UnreachableCode")
};

#[derive(Default)]
struct UnreachableCode<'a> {
    redefined: HashSet<&'a str>,
    instance_evals: usize,
}

impl<'a> UnreachableCode<'a> {
    fn is_flow_expression(&mut self, node: Node<'a>) -> bool {
        match node.kind() {
            Kind::Return | Kind::Next | Kind::Break | Kind::Retry | Kind::Redo => true,
            Kind::Send if is_terminating_call(node) => {
                node.receiver().is_some()
                    || (self.instance_evals == 0 && !self.redefined.contains(node.method_name()))
            }
            Kind::Begin | Kind::Kwbegin => node
                .child_nodes()
                .any(|child| self.is_flow_expression(child)),
            Kind::Def | Kind::Defs => {
                self.redefined.insert(node.method_name());
                false
            }
            _ => is_every_branch(node, |branch| self.is_flow_expression(branch)),
        }
    }
}

impl<'a> Cop<'a> for UnreachableCode<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_block() {
            self.instance_evals += usize::from(node.is_method("instance_eval"));
            return;
        }
        let expressions: Vec<_> = node.child_nodes().collect();
        let last = expressions.len().saturating_sub(1);
        let flow = expressions[..last]
            .iter()
            .position(|&expression| self.is_flow_expression(expression));
        for expression in flow.iter().flat_map(|&index| &expressions[index + 1..]) {
            cx.offense(*expression, "Unreachable code detected.");
        }
    }

    fn after_node(&mut self, node: Node<'a>, _cx: &Cx<'a>) {
        self.instance_evals -= usize::from(node.is_method("instance_eval"));
    }
}
