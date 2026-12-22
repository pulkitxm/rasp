use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::first_element_line_break::check_children;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    make: |_| Box::new(FirstHashElementLineBreak),
    ..CopDef::new("Layout/FirstHashElementLineBreak")
};

struct FirstHashElementLineBreak;

impl<'a> Cop<'a> for FirstHashElementLineBreak {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.loc_begin().is_some() {
            let children: Vec<_> = node.child_nodes().collect();
            check_children(
                cx,
                node,
                &children,
                "Add a line break before the first element of a multi-line hash.",
            );
        }
    }
}
