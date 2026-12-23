use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{
    Language, PENDING_EXAMPLES, REGULAR_EXAMPLE_GROUPS, REGULAR_EXAMPLES, SKIPPED_EXAMPLE_GROUPS,
    SKIPPED_EXAMPLES,
};
use crate::cops::rspec::scope::is_inside_example_group;
use crate::cops::rspec::skip_or_pending::is_skipped_in_metadata;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    make: |_| Box::new(Pending),
    ..CopDef::new("RSpec/Pending")
};

struct Pending;

fn is_pending(language: &Language, node: Node<'_>) -> bool {
    let is_example_call = node.has_arguments() && language.is_own_call(node, REGULAR_EXAMPLES);
    let is_group = language.is_rspec_call(node, REGULAR_EXAMPLE_GROUPS);
    language.is_rspec_call(node, SKIPPED_EXAMPLE_GROUPS)
        || language.is_own_call(node, SKIPPED_EXAMPLES.or(PENDING_EXAMPLES))
        || ((is_example_call || is_group) && is_skipped_in_metadata(node))
        || (is_example_call && node.block_node().is_none())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if is_pending(language, node) && is_inside_example_group(language, node) {
        cx.offense(node, "Pending spec found.");
    }
}

impl<'a> Cop<'a> for Pending {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
