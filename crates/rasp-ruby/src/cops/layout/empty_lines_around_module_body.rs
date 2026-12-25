use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::check_body;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundModuleBody),
    ..CopDef::new("Layout/EmptyLinesAroundModuleBody")
};

struct EmptyLinesAroundModuleBody;

impl<'a> Cop<'a> for EmptyLinesAroundModuleBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_body(cx, "module", cx.style(), node, node.body(), None);
    }
}
