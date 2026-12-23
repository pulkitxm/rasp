use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::is_inside_example;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    make: |_| Box::new(VoidExpect),
    ..CopDef::new("RSpec/VoidExpect")
};

struct VoidExpect;

fn is_expect(node: Node<'_>) -> bool {
    if node.is(Kind::Block) {
        return node.arguments().is_empty()
            && node
                .send_node()
                .is_some_and(|call| is_own(call, &["expect"]));
    }
    is_own(node, &["expect"])
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let parent = node.parent().filter(|_| is_expect(node))?;
    let is_void = parent.is(Kind::Begin)
        || (parent.is(Kind::Block) && parent.body().is_some_and(|body| body == node));
    if is_void && is_inside_example(Language::of(cx), node) {
        let message =
            "Do not use `expect()` without `.to` or `.not_to`. Chain the methods or remove it.";
        cx.offense(node, message);
    }
    Some(())
}

impl<'a> Cop<'a> for VoidExpect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
