use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::element_line_breaks::{arguments_with_pairs, check_line_breaks};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    autocorrect: true,
    make: |_| Box::new(MultilineMethodArgumentLineBreaks),
    ..CopDef::new("Layout/MultilineMethodArgumentLineBreaks")
};

struct MultilineMethodArgumentLineBreaks;

impl<'a> Cop<'a> for MultilineMethodArgumentLineBreaks {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_method("[]=") {
            check_line_breaks(
                cx,
                &arguments_with_pairs(node),
                "Each argument in a multi-line method call must start on a separate line.",
            );
        }
    }
}
