use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Preexe],
    make: |_| Box::new(BeginBlock),
    ..CopDef::new("Style/BeginBlock")
};

struct BeginBlock;

impl<'a> Cop<'a> for BeginBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(keyword) = node.loc_keyword() {
            cx.offense(keyword, "Avoid the use of `BEGIN` blocks.");
        }
    }
}
