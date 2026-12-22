use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::check_body;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Kwbegin],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundBeginBody),
    ..CopDef::new("Layout/EmptyLinesAroundBeginBody")
};

struct EmptyLinesAroundBeginBody;

impl<'a> Cop<'a> for EmptyLinesAroundBeginBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_body(cx, "`begin`", "no_empty_lines", node, None, None);
    }
}
