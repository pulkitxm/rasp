use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::trailing_comma::{Item, check};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    autocorrect: true,
    make: |_| Box::new(TrailingCommaInArguments),
    ..CopDef::new("Style/TrailingCommaInArguments")
};

struct TrailingCommaInArguments;

impl<'a> Cop<'a> for TrailingCommaInArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_parenthesized() && !node.is_method("[]") {
            return;
        }
        if let Some(last) = node.last_argument() {
            let after = cx.range(last.end_pos(), node.end_pos());
            check(cx, node, &node.arguments(), Item::Parameter, after);
        }
    }
}
