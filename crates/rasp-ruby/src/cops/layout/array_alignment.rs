use crate::alignment::{Base, check_alignment};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(ArrayAlignment),
    ..CopDef::new("Layout/ArrayAlignment")
};

struct ArrayAlignment;

impl<'a> Cop<'a> for ArrayAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let items: Vec<_> = node.child_nodes().collect();
        if items.len() < 2 || node.parent().is_some_and(|n| n.is(Kind::Masgn)) {
            return;
        }
        if cx.is_style("with_fixed_indentation") {
            let owner = if node.is_bracketed() {
                Some(node)
            } else {
                node.parent()
            };
            let line = owner.map_or(1, Node::first_line);
            check_alignment(
                cx,
                &items,
                Base::Column(cx.line_indentation(line) + cx.indentation_width()),
                "Use one level of indentation for elements following the first line of a \
                 multi-line array.",
            );
        } else {
            check_alignment(
                cx,
                &items,
                Base::First,
                "Align the elements of an array literal if they span more than one line.",
            );
        }
    }
}
