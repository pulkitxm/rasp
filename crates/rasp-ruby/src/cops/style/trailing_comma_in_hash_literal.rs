use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::trailing_comma::{Item, check_literal};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    make: |_| Box::new(TrailingCommaInHashLiteral),
    ..CopDef::new("Style/TrailingCommaInHashLiteral")
};

struct TrailingCommaInHashLiteral;

impl<'a> Cop<'a> for TrailingCommaInHashLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_literal(cx, node, Item::Hash);
    }
}
