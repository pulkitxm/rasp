use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::code_length::check_code_length;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Casgn],
    make: |_| Box::new(ModuleLength),
    ..CopDef::new("Metrics/ModuleLength")
};

crate::patterns! {
    MODULE_DEFINITION = "(casgn nil? _ (any_block (send (const {nil? cbase} :Module) :new) ...))";
}

struct ModuleLength;

impl<'a> Cop<'a> for ModuleLength {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Module) || MODULE_DEFINITION.matches(node) {
            check_code_length(cx, node, "Module");
        }
    }
}
