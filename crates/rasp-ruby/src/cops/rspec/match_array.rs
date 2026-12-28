use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::only_argument;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["match_array"],
    autocorrect: true,
    make: |_| Box::new(MatchArray),
    ..CopDef::new("RSpec/MatchArray")
};

struct MatchArray;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let array = node
        .first_argument()
        .filter(|array| array.is(Kind::Array))?;
    let is_only = only_argument(node).is_some();
    let is_empty = array.child_count() == 0 && is_only && node.receiver().is_none();
    if is_empty || array.is_percent_literal() {
        return None;
    }
    let message = "Prefer `contain_exactly` when matching an array literal.";
    cx.add(node, message, |fix| {
        if is_only {
            let elements: Vec<_> = array.child_nodes().map(Node::source).collect();
            fix.replace(node, format!("contain_exactly({})", elements.join(", ")));
        }
    });
    Some(())
}

impl<'a> Cop<'a> for MatchArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
