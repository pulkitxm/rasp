use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::element_line_breaks::check_line_breaks;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    make: |_| Box::new(MultilineHashKeyLineBreaks),
    ..CopDef::new("Layout/MultilineHashKeyLineBreaks")
};

struct MultilineHashKeyLineBreaks;

impl<'a> Cop<'a> for MultilineHashKeyLineBreaks {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.loc_begin().is_some() {
            let children: Vec<_> = node.child_nodes().collect();
            check_line_breaks(
                cx,
                &children,
                "Each key in a multi-line hash must start on a separate line.",
            );
        }
    }
}
