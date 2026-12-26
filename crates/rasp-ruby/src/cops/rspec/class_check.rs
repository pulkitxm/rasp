use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["be_a", "be_a_kind_of", "be_an", "be_kind_of"],
    autocorrect: true,
    make: |_| Box::new(ClassCheck),
    ..CopDef::new("RSpec/ClassCheck")
};

struct ClassCheck;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let accepted: &[&str] = if cx.is_style("be_a") {
        &["be_a", "be_an"]
    } else {
        &["be_a_kind_of", "be_kind_of"]
    };
    let current = node.method_name();
    if node.receiver().is_some() || accepted.contains(&current) {
        return None;
    }
    let (selector, preferred) = (node.loc_selector()?, cx.style());
    let message = format!("Prefer `{preferred}` over `{current}`.");
    cx.add(selector, message, |fix| fix.replace(selector, preferred));
    Some(())
}

impl<'a> Cop<'a> for ClassCheck {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
