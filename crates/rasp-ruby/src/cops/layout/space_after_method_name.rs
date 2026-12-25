use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(SpaceAfterMethodName),
    ..CopDef::new("Layout/SpaceAfterMethodName")
};

struct SpaceAfterMethodName;

impl<'a> Cop<'a> for SpaceAfterMethodName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(args) = node.args_node().filter(|args| args.is_parenthesized_call()) else {
            return;
        };
        let space = args.range().begin().adjust(-1, 0);
        if space.is(" ") {
            cx.add(
                space,
                "Do not put a space between a method name and the opening parenthesis.",
                |fix| fix.remove(space),
            );
        }
    }
}
