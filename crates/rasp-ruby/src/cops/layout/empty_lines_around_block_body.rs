use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::{block_body_start_line, check_body};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundBlockBody),
    ..CopDef::new("Layout/EmptyLinesAroundBlockBody")
};

struct EmptyLinesAroundBlockBody;

impl<'a> Cop<'a> for EmptyLinesAroundBlockBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let first_line = block_body_start_line(node);
        check_body(cx, "block", cx.style(), node, node.body(), first_line);
    }
}
