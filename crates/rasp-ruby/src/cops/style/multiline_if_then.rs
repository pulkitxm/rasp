use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(MultilineIfThen),
    ..CopDef::new("Style/MultilineIfThen")
};

struct MultilineIfThen;

impl<'a> Cop<'a> for MultilineIfThen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(then) = node.loc_begin().filter(|_| node.is_then()) else {
            return;
        };
        if node.is_modifier_form()
            || node.is_ternary()
            || !node.is_multiline()
            || !node.range().contains(then)
            || node.if_branch().map(Node::first_line) == Some(then.line())
        {
            return;
        }
        let message = format!("Do not use `then` for multi-line `{}`.", node.keyword());
        cx.add(then, message, |fix| {
            fix.remove(with_surrounding_space(then, Space::LEFT));
        });
    }
}
