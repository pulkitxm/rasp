use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    make: |_| Box::new(UnlessLogicalOperators),
    ..CopDef::new("Style/UnlessLogicalOperators")
};

struct UnlessLogicalOperators;

fn has_mixed_operators(condition: Node<'_>) -> bool {
    [(Kind::And, Kind::Or), (Kind::Or, Kind::And)]
        .iter()
        .any(|&(kind, other)| {
            let is_containing_other =
                condition.is(kind) && condition.descendants().any(|node| node.is(other));
            let mut operators = condition
                .each_node()
                .filter(|node| node.is(kind))
                .map(Node::operator_text);
            let first = operators.next();
            is_containing_other || operators.any(|operator| Some(operator) != first)
        })
}

impl<'a> Cop<'a> for UnlessLogicalOperators {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(condition) = node.condition().filter(|_| node.is_unless()) else {
            return;
        };
        if cx.is_style("forbid_mixed_logical_operators") && has_mixed_operators(condition) {
            cx.offense(node, "Do not use mixed logical operators in an `unless`.");
        } else if cx.is_style("forbid_logical_operators") && condition.kind().is_operator_keyword()
        {
            cx.offense(node, "Do not use any logical operator in an `unless`.");
        }
    }
}
