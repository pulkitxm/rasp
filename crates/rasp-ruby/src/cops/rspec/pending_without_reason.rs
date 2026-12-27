use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{
    EXAMPLE_GROUPS, EXAMPLES, Language, PENDING_EXAMPLES, SKIPPED_EXAMPLE_GROUPS, SKIPPED_EXAMPLES,
    is_explicit_rspec,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    make: |_| Box::new(PendingWithoutReason),
    ..CopDef::new("RSpec/PendingWithoutReason")
};

struct PendingWithoutReason;

fn is_skipping(node: Node<'_>) -> bool {
    node.is(Kind::Sym) && matches!(node.sym(0), Some("pending" | "skip"))
}

fn skipping_metadata(call: Node<'_>) -> Option<&str> {
    let arguments = call.arguments();
    let is_true = |pair: &Node<'_>| pair.value().is_some_and(|value| value.is(Kind::True));
    let symbol = arguments
        .iter()
        .copied()
        .find(|argument| is_skipping(*argument));
    symbol
        .or_else(|| {
            arguments
                .last()
                .filter(|last| last.is(Kind::Hash))?
                .pairs()
                .into_iter()
                .filter(is_true)
                .filter_map(Node::key)
                .find(|key| is_skipping(*key))
        })?
        .sym(0)
}

fn containing_node(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.block_node().unwrap_or(node).parent()?;
    parent
        .parent()
        .filter(|_| parent.is(Kind::Begin))
        .or(Some(parent))
}

fn pending_name<'a>(language: &Language, node: Node<'a>) -> Option<&'a str> {
    if language.is_rspec_call(node, EXAMPLE_GROUPS.or(EXAMPLES))
        && let Some(name) = skipping_metadata(node)
    {
        return Some(name);
    }
    let container = containing_node(node)?;
    let is_skipping_example = language.is_own_call(node, SKIPPED_EXAMPLES.or(PENDING_EXAMPLES));
    let block = node.block_node();
    let is_explicit_group = block.is_some_and(|block| language.is_example_group(block))
        && node.receiver().is_some_and(is_explicit_rspec);
    if language.is_spec_group(container) || is_explicit_group {
        if is_skipping_example && (block.is_some() || !node.has_arguments()) {
            return Some(node.method_name());
        }
        return language
            .is_rspec_call(node, SKIPPED_EXAMPLE_GROUPS)
            .then_some("skip");
    }
    let is_bare = is_skipping_example && !node.has_arguments();
    (is_bare && language.is_example(container)).then(|| node.method_name())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    if let Some(name) = pending_name(Language::of(cx), node) {
        cx.offense(node, format!("Give the reason for {name}."));
    }
}

impl<'a> Cop<'a> for PendingWithoutReason {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
