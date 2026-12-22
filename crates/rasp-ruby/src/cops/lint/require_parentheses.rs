use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    make: |_| Box::new(RequireParentheses),
    ..CopDef::new("Lint/RequireParentheses")
};

struct RequireParentheses;

const MSG: &str = "Use parentheses in the method call to avoid confusion about precedence.";

fn is_operator(node: Node<'_>) -> bool {
    node.kind().is_operator_keyword()
}

impl<'a> Cop<'a> for RequireParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(first) = node.first_argument().filter(|_| !node.is_parenthesized()) else {
            return;
        };
        if first.is(Kind::If) && first.is_ternary() {
            if !node.is_method("[]")
                && !node.is_assignment_method()
                && let Some(condition) = first.condition().filter(|c| is_operator(*c))
            {
                cx.offense(node.range().with_end(condition.end_pos()), MSG);
            }
        } else if node.is_predicate_method() && node.last_argument().is_some_and(is_operator) {
            cx.offense(node, MSG);
        }
    }
}
