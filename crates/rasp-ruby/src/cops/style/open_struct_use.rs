use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    make: |_| Box::new(OpenStructUse),
    ..CopDef::new("Style/OpenStructUse")
};

struct OpenStructUse;

impl<'a> Cop<'a> for OpenStructUse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_definition = node.sibling_index() == Some(0)
            && node
                .parent()
                .is_some_and(|parent| parent.is_any(&[Kind::Class, Kind::Module]));
        if node.is_global_const("OpenStruct") && !is_definition {
            cx.offense(
                node,
                "Avoid using `OpenStruct`; use `Struct`, `Hash`, a class or test doubles instead.",
            );
        }
    }
}
