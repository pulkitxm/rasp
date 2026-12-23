use super::is_result_used;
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

fn is_list_in_block(each: Node<'_>, reverse: Node<'_>) -> bool {
    let (Some(list), Some(block)) = (reverse.receiver(), each.block_node()) else {
        return false;
    };
    let mut parts = block.body().into_iter().flat_map(Node::each_node);
    parts.any(|part| part == list)
}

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
    cx.add(range, message, |fix| {
        if !cx.keeps_code() || !(is_result_used(node) || is_list_in_block(node, reverse)) {
            fix.replace(range, "reverse_each");
        }
    });
    Some(())
}

impl<'a> Cop<'a> for ReverseEach {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
