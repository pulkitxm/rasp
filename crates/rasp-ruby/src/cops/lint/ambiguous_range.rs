use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Irange, Kind::Erange],
    autocorrect: true,
    make: |_| Box::new(AmbiguousRange),
    ..CopDef::new("Lint/AmbiguousRange")
};

struct AmbiguousRange;

const MSG: &str = "Wrap complex range boundaries with parentheses to avoid ambiguity.";

fn is_rational_literal(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 3
        && node.is_method("/")
        && node.receiver().is_some_and(|n| n.is(Kind::Int))
        && node.node(2).is_some_and(|n| n.is(Kind::Rational))
}

fn is_acceptable_call(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if node.is_unary_operation() {
        return true;
    }
    if node.receiver().is_some_and(Node::is_basic_literal)
        || (node.is_operator_method() && !node.is_method("[]"))
    {
        return false;
    }
    !cx.config.truthy("RequireParenthesesForMethodChains") || node.receiver().is_none()
}

fn is_acceptable(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is_any(&[Kind::Begin, Kind::Const, Kind::Self_])
        || node.is_literal()
        || is_rational_literal(node)
        || node.kind().is_variable()
        || (node.is_call() && is_acceptable_call(cx, node))
}

impl<'a> Cop<'a> for AmbiguousRange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for boundary in node.child_nodes() {
            if !is_acceptable(cx, boundary) {
                cx.add(boundary, MSG, |fix| fix.wrap(boundary, "(", ")"));
            }
        }
    }
}
