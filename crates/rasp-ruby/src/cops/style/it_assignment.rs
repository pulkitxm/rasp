use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Restarg,
        Kind::Lvasgn,
        Kind::Arg,
        Kind::Blockarg,
        Kind::Kwarg,
        Kind::Optarg,
        Kind::Kwoptarg,
        Kind::Kwrestarg,
    ],
    make: |_| Box::new(ItAssignment),
    ..CopDef::new("Style/ItAssignment")
};

struct ItAssignment;

impl<'a> Cop<'a> for ItAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.sym(0) == Some("it")
            && let Some(name) = node.loc_name()
        {
            cx.offense(
                name,
                "`it` is the default block parameter; consider another name.",
            );
        }
    }
}
