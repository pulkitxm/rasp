use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Until, Kind::While, Kind::If],
    make: |_| Box::new(LiteralAssignmentInCondition),
    ..CopDef::new("Lint/LiteralAssignmentInCondition")
};

struct LiteralAssignmentInCondition;

fn is_all_literals(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Dstr | Kind::Xstr => false,
        Kind::Array => node.child_nodes().all(is_all_literals),
        Kind::Hash => node
            .pairs()
            .into_iter()
            .flat_map(Node::child_nodes)
            .all(is_all_literals),
        kind => kind.is_literal(),
    }
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if node.kind().is_equals_asgn()
        && let (Some(operator), Some(rhs)) = (node.loc_operator(), node.expression())
        && is_all_literals(rhs)
    {
        let message = format!(
            "Don't use literal assignment `= {}` in conditional, should be `==` or non-literal \
             operand.",
            rhs.source()
        );
        cx.offense(operator.join(rhs.range().end()), message);
    }
    let body = (node.is_any_block() || node.is_any_def())
        .then(|| node.body())
        .flatten();
    for child in node.child_nodes() {
        if body != Some(child) {
            check(cx, child);
        }
    }
}

impl<'a> Cop<'a> for LiteralAssignmentInCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(condition) = node.condition() {
            check(cx, condition);
        }
    }
}
