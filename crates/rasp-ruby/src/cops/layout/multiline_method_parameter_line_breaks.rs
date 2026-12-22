use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::element_line_breaks::check_line_breaks;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(MultilineMethodParameterLineBreaks),
    ..CopDef::new("Layout/MultilineMethodParameterLineBreaks")
};

struct MultilineMethodParameterLineBreaks;

impl<'a> Cop<'a> for MultilineMethodParameterLineBreaks {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_line_breaks(
            cx,
            &node.arguments(),
            "Each parameter in a multi-line method definition must start on a separate line.",
        );
    }
}
