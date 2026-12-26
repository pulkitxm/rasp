use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["double", "spy"],
    make: |_| Box::new(VerifiedDoubles),
    ..CopDef::new("RSpec/VerifiedDoubles")
};

struct VerifiedDoubles;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let name = node.first_argument();
    let is_nameless = name.is_none_or(|name| name.is(Kind::Hash));
    let is_symbolic = name.is_some_and(|name| name.is(Kind::Sym));
    if node.receiver().is_none()
        && !(is_nameless && cx.config.truthy("IgnoreNameless"))
        && !(is_symbolic && cx.config.truthy("IgnoreSymbolicNames"))
    {
        cx.offense(node, "Prefer using verifying doubles over normal doubles.");
    }
}

impl<'a> Cop<'a> for VerifiedDoubles {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
