use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::first_element_line_break::{check_children, is_preceded_by};
use crate::cops::shared::line_breakable::is_compact_array_enforced;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(FirstArrayElementLineBreak),
    ..CopDef::new("Layout/FirstArrayElementLineBreak")
};

struct FirstArrayElementLineBreak;

impl<'a> Cop<'a> for FirstArrayElementLineBreak {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if (node.loc_begin().is_none() && !is_preceded_by(node, node.column(), "="))
            || (cx.config.truthy("AllowImplicitArrayLiterals") && !node.is_bracketed())
            || (node.is_square_brackets()
                && node
                    .node(0)
                    .is_some_and(|first| first.source().starts_with('['))
                && is_compact_array_enforced(cx))
        {
            return;
        }
        let children: Vec<_> = node.child_nodes().collect();
        check_children(
            cx,
            node,
            &children,
            "Add a line break before the first element of a multi-line array.",
        );
    }
}
