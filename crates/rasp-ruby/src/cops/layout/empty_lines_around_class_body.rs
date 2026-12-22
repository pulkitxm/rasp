use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines_around_body::check_body;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundClassBody),
    ..CopDef::new("Layout/EmptyLinesAroundClassBody")
};

struct EmptyLinesAroundClassBody;

impl<'a> Cop<'a> for EmptyLinesAroundClassBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let parent = node.is(Kind::Class).then(|| node.node(1)).flatten();
        let first_line = parent.map(Node::last_line);
        check_body(cx, "class", cx.style(), node, node.body(), first_line);
    }
}
