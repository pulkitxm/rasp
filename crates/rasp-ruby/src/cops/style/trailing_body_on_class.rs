use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::line_break_corrector::check_trailing_body;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(TrailingBodyOnClass),
    ..CopDef::new("Style/TrailingBodyOnClass")
};

struct TrailingBodyOnClass;

impl<'a> Cop<'a> for TrailingBodyOnClass {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let message = "Place the first line of class body on its own line.";
        check_trailing_body(cx, node, message);
    }
}
