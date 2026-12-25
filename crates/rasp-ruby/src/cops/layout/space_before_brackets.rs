use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["[]", "[]="],
    autocorrect: true,
    make: |_| Box::new(SpaceBeforeBrackets),
    ..CopDef::new("Layout/SpaceBeforeBrackets")
};

struct SpaceBeforeBrackets;

impl<'a> Cop<'a> for SpaceBeforeBrackets {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (None, Some(receiver), Some(selector)) =
            (node.loc_dot(), node.receiver(), node.loc_selector())
        else {
            return;
        };
        let space = cx.range(receiver.end_pos(), selector.begin_pos());
        if !space.is_empty() {
            cx.add(
                space,
                "Remove the space before the opening brackets.",
                |fix| {
                    fix.remove(space);
                },
            );
        }
    }
}
