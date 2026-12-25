use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Postexe],
    autocorrect: true,
    make: |_| Box::new(EndBlock),
    ..CopDef::new("Style/EndBlock")
};

struct EndBlock;

const MSG: &str = "Avoid the use of `END` blocks. Use `Kernel#at_exit` instead.";

impl<'a> Cop<'a> for EndBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(keyword) = node.loc_keyword() {
            cx.add(keyword, MSG, |fix| fix.replace(keyword, "at_exit"));
        }
    }
}
