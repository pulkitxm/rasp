use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["!"],
    autocorrect: true,
    make: |_| Box::new(SpaceAfterNot),
    ..CopDef::new("Layout/SpaceAfterNot")
};

struct SpaceAfterNot;

impl<'a> Cop<'a> for SpaceAfterNot {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (true, Some(receiver), Some(selector)) =
            (node.is_prefix_bang(), node.receiver(), node.selector())
        else {
            return;
        };
        let is_tilde =
            receiver.is(Kind::Send) && receiver.is_unary_operation() && receiver.is_method("~");
        if receiver.begin_pos() - node.begin_pos() <= 1 || is_tilde {
            return;
        }
        let space = cx.range(selector.end_pos(), receiver.begin_pos());
        cx.add(
            node,
            "Do not leave space between `!` and its argument.",
            |fix| fix.remove(space),
        );
    }
}
