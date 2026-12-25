use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::uncommunicative_name::check_names;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(BlockParameterName),
    ..CopDef::new("Naming/BlockParameterName")
};

struct BlockParameterName;

impl<'a> Cop<'a> for BlockParameterName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_names(cx, &node.arguments(), "block parameter");
    }
}
