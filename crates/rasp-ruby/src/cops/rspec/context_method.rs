use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_static_call;
use crate::cops::rspec::literal::is_method_description;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(ContextMethod),
    ..CopDef::new("RSpec/ContextMethod")
};

struct ContextMethod;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| is_static_call(*call, &["context"]))?;
    let description = call
        .first_argument()
        .filter(|name| is_method_description(*name))?;
    let selector = call.loc_selector()?;
    let message = "Use `describe` for testing methods.";
    cx.add(description, message, |fix| {
        fix.replace(selector, "describe")
    });
    Some(())
}

impl<'a> Cop<'a> for ContextMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
