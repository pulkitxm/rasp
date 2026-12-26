use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["be", "be_nil"],
    autocorrect: true,
    make: |_| Box::new(BeNil),
    ..CopDef::new("RSpec/BeNil")
};

struct BeNil;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if node.receiver().is_some() {
        return None;
    }
    if cx.is_style("be") {
        if node.is_method("be_nil") && !node.has_arguments() {
            let message = "Prefer `be(nil)` over `be_nil`.";
            cx.add(node, message, |fix| fix.replace(node, "be(nil)"));
        }
    } else if node.is_method("be") && only_argument(node)?.is(Kind::Nil) {
        let message = "Prefer `be_nil` over `be(nil)`.";
        cx.add(node, message, |fix| fix.replace(node, "be_nil"));
    }
    Some(())
}

impl<'a> Cop<'a> for BeNil {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
