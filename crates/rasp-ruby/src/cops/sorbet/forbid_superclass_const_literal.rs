use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(ForbidSuperclassConstLiteral),
    ..CopDef::new("Sorbet/ForbidSuperclassConstLiteral")
};

struct ForbidSuperclassConstLiteral;

impl<'a> Cop<'a> for ForbidSuperclassConstLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(superclass) = node.node(1).filter(|parent| parent.is(Kind::Send)) {
            cx.offense(
                superclass,
                "Superclasses must only contain constant literals",
            );
        }
    }
}
