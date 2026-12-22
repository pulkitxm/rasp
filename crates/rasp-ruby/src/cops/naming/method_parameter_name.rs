use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::uncommunicative_name::check_names;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    make: |_| Box::new(MethodParameterName),
    ..CopDef::new("Naming/MethodParameterName")
};

struct MethodParameterName;

impl<'a> Cop<'a> for MethodParameterName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_names(cx, &node.arguments(), "method parameter");
    }
}
