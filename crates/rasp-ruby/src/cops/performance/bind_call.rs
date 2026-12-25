use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["call"],
    min_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(BindCall),
    ..CopDef::new("Performance/BindCall")
};

crate::patterns! {
    BIND = r"(send $(send _ :bind $_) :call ...)";
}

struct BindCall;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = BIND.captures(node)?;
    let (bind, bound) = (found[0].node()?, found[1].node()?);
    let arguments = sources(&node.arguments());
    let comma = if arguments.is_empty() { "" } else { ", " };
    let range = bind.loc_selector()?.with_end(node.end_pos());
    let bound = bound.source();
    let better = format!("bind_call({bound}{comma}{arguments})");
    cx.add(
        range,
        format!("Use `{better}` instead of `bind({bound}).call({arguments})`."),
        |fix| fix.replace(range, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for BindCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
