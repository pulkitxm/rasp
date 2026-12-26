use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["skip"],
    make: |_| Box::new(SkipWithoutReason),
    ..CopDef::new("Minitest/SkipWithoutReason")
};

struct SkipWithoutReason;

fn is_blank(reason: Node<'_>) -> bool {
    reason.is(Kind::Str) && reason.str_value() == Some("")
}

fn condition(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    match parent.kind() {
        Kind::If | Kind::Case => Some(parent),
        Kind::When => parent.parent(),
        _ => None,
    }
}

fn is_always_skipped(condition: Node<'_>) -> bool {
    let branches: Vec<_> = condition.branches().into_iter().flatten().collect();
    let is_skip = |branch: &Node<'_>| branch.is(Kind::Send) && branch.is_method("skip");
    branches.len() > 1 && branches.iter().all(is_skip)
}

impl<'a> Cop<'a> for SkipWithoutReason {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_handler = |parent: Node<'_>| parent.is(Kind::Resbody);
        if node.receiver().is_none()
            && node.first_argument().is_none_or(is_blank)
            && condition(node).is_none_or(is_always_skipped)
            && !node.parent().is_some_and(is_handler)
        {
            cx.offense(node, "Add a reason explaining why the test is skipped.");
        }
    }
}
