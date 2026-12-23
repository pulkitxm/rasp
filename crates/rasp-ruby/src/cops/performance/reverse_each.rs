use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each"],
    autocorrect: true,
    make: |_| Box::new(ReverseEach),
    ..CopDef::new("Performance/ReverseEach")
};

crate::patterns! {
    REVERSE = r"(call $(call _ :reverse) :each)";
}

struct ReverseEach;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let reverse = REVERSE.captures(node)?[0].node()?;
    let is_using = |ancestor: Node<'_>| {
        ancestor.is_assignment() || ancestor.is_any(&[Kind::Send, Kind::Return])
    };
    if node.ancestors().any(is_using) {
        return None;
    }
    let range = reverse.loc_selector()?.join(node.loc_selector()?);
    let message = "Use `reverse_each` instead of `reverse.each`.";
    cx.add(range, message, |fix| fix.replace(range, "reverse_each"));
    Some(())
}

impl<'a> Cop<'a> for ReverseEach {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
