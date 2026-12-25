use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["it"],
    max_ruby: 33,
    make: |_| Box::new(ItWithoutArgumentsInBlock),
    ..CopDef::new("Lint/ItWithoutArgumentsInBlock")
};

struct ItWithoutArgumentsInBlock;

const MSG: &str = "`it` calls without arguments will refer to the first block param in Ruby 3.4; \
                   use `it()` or `self.it`.";

impl<'a> Cop<'a> for ItWithoutArgumentsInBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_plain_block = node
            .ancestor_of(&[Kind::Block])
            .and_then(Node::args_node)
            .is_some_and(|args| args.expr().is_none());
        if is_in_plain_block
            && node.child_count() == 2
            && node.receiver().is_none()
            && !node.is_parenthesized()
            && !node.is_block_literal()
        {
            cx.offense(node, MSG);
        }
    }
}
