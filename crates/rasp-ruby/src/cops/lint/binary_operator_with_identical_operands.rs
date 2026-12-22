use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or, Kind::And, Kind::Send],
    methods: &[
        "==", "!=", "===", "<=>", "=~", "&&", "||", ">", ">=", "<", "<=", "|", "^",
    ],
    make: |_| Box::new(BinaryOperatorWithIdenticalOperands),
    ..CopDef::new("Lint/BinaryOperatorWithIdenticalOperands")
};

struct BinaryOperatorWithIdenticalOperands;

impl<'a> Cop<'a> for BinaryOperatorWithIdenticalOperands {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (left, right, operator) = if node.is(Kind::Send) {
            if !node.is_binary_operation() {
                return;
            }
            (node.receiver(), node.first_argument(), node.method_name())
        } else {
            (node.lhs(), node.rhs(), node.operator_text())
        };
        if left == right {
            cx.offense(
                node,
                format!("Binary operator `{operator}` has identical operands."),
            );
        }
    }
}
