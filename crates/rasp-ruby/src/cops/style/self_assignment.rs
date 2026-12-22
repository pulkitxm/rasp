use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Lvasgn, Kind::Ivasgn, Kind::Cvasgn],
    autocorrect: true,
    make: |_| Box::new(SelfAssignment),
    ..CopDef::new("Style/SelfAssignment")
};

struct SelfAssignment;

const OPERATORS: &[&str] = &["+", "-", "*", "**", "/", "%", "^", "<<", ">>", "|", "&"];

fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.is(Kind::Begin)
        && node.child_count() == 1
        && let Some(inner) = node.node(0)
    {
        node = inner;
    }
    node
}

fn operation(node: Node<'_>) -> Option<(Option<Node<'_>>, &str, Node<'_>)> {
    if node.is(Kind::Send) {
        let &[argument] = node.arguments().as_slice() else {
            return None;
        };
        return node
            .is_method_in(OPERATORS)
            .then(|| (node.receiver(), node.method_name(), argument));
    }
    (node.kind().is_operator_keyword() && node.is_logical_operator())
        .then(|| Some((node.lhs(), node.operator_text(), node.rhs()?)))
        .flatten()
}

impl<'a> Cop<'a> for SelfAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let kind = match node.kind() {
            Kind::Lvasgn => Kind::Lvar,
            Kind::Ivasgn => Kind::Ivar,
            _ => Kind::Cvar,
        };
        let (Some(value), Some(equals)) = (node.rhs(), node.loc_operator()) else {
            return;
        };
        let Some((Some(target), operator, argument)) = operation(unparenthesized(value)) else {
            return;
        };
        if !target.is(kind) || target.sym(0) != node.sym(0) {
            return;
        }
        let message = format!("Use self-assignment shorthand `{operator}=`.");
        cx.add(node, message, |fix| {
            fix.insert_before(equals, operator);
            fix.replace(value, argument.source());
        });
    }
}
