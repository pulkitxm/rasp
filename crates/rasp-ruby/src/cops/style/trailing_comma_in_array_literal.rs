use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::trailing_comma::{Item, check_literal};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(TrailingCommaInArrayLiteral),
    ..CopDef::new("Style/TrailingCommaInArrayLiteral")
};

struct TrailingCommaInArrayLiteral;

impl<'a> Cop<'a> for TrailingCommaInArrayLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_square_brackets() {
            check_literal(cx, node, Item::Array);
        }
    }
}
