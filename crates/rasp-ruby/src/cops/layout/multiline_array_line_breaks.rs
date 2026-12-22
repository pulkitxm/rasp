use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::element_line_breaks::check_line_breaks;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(MultilineArrayLineBreaks),
    ..CopDef::new("Layout/MultilineArrayLineBreaks")
};

struct MultilineArrayLineBreaks;

impl<'a> Cop<'a> for MultilineArrayLineBreaks {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let children: Vec<_> = node.child_nodes().collect();
        check_line_breaks(
            cx,
            &children,
            "Each item in a multi-line array must start on a separate line.",
        );
    }
}
