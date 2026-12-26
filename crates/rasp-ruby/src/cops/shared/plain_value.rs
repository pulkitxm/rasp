use crate::ast::Node;
use crate::kind::Kind;

#[must_use]
pub fn is_plain_value(value: Node<'_>) -> bool {
    value.each_node().all(|node| {
        let is_variable = node.is_any(&[
            Kind::Lvar,
            Kind::Ivar,
            Kind::Cvar,
            Kind::Gvar,
            Kind::Const,
            Kind::Cbase,
            Kind::Self_,
        ]);
        is_variable || node.is(Kind::Pair) || (node.is_literal() && !node.is(Kind::Xstr))
    })
}
