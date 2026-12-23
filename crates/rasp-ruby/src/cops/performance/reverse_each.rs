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

const NEW_LISTS: &[&str] = &[
    "chars",
    "collect",
    "compact",
    "drop",
    "each_slice",
    "each_with_index",
    "filter",
    "filter_map",
    "flat_map",
    "flatten",
    "keys",
    "lines",
    "map",
    "partition",
    "reject",
    "select",
    "sort",
    "sort_by",
    "split",
    "take",
    "uniq",
    "values",
];

fn is_new_list(list: Node<'_>) -> bool {
    list.is(Kind::Array)
        || (list.receiver().is_some() && list.is_method_in(NEW_LISTS))
        || (list.is_any_block()
            && list
                .send_node()
                .is_some_and(|call| call.receiver().is_some() && call.is_method_in(NEW_LISTS)))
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
        let keeps_list = reverse.receiver().is_some_and(is_new_list) && !is_result_used(node);
        if keeps_list || !cx.keeps_code() {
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
