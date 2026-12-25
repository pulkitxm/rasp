use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::line_break_corrector::check_trailing_body;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(TrailingBodyOnMethodDefinition),
    ..CopDef::new("Style/TrailingBodyOnMethodDefinition")
};

struct TrailingBodyOnMethodDefinition;

impl<'a> Cop<'a> for TrailingBodyOnMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_endless() {
            let message =
                "Place the first line of a multi-line method definition's body on its own line.";
            check_trailing_body(cx, node, message);
        }
    }
}
