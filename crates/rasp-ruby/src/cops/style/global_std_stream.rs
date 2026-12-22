use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    autocorrect: true,
    make: |_| Box::new(GlobalStdStream),
    ..CopDef::new("Style/GlobalStdStream")
};

struct GlobalStdStream;

fn is_assigned_to(node: Node<'_>, variable: &str) -> bool {
    node.namespace().is_none()
        && node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Gvasgn) && parent.sym(0) == Some(variable))
}

impl<'a> Cop<'a> for GlobalStdStream {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let variable = match node.short_name() {
            "STDIN" => "$stdin",
            "STDOUT" => "$stdout",
            "STDERR" => "$stderr",
            _ => return,
        };
        let is_top_level = node.namespace().is_none_or(|space| space.is(Kind::Cbase));
        if is_top_level && !is_assigned_to(node, variable) {
            let message = format!("Use `{variable}` instead of `{}`.", node.short_name());
            cx.add(node, message, |fix| fix.replace(node, variable));
        }
    }
}
