use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_raises"],
    make: |_| Box::new(AssertRaisesWithRegexpArgument),
    ..CopDef::new("Minitest/AssertRaisesWithRegexpArgument")
};

const MESSAGE: &str =
    "Do not pass regular expression literals to `assert_raises`. Test the resulting exception.";

struct AssertRaisesWithRegexpArgument;

impl<'a> Cop<'a> for AssertRaisesWithRegexpArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let last = node.last_argument();
        if last.is_some_and(|argument| argument.is(Kind::Regexp)) {
            cx.offense(node, MESSAGE);
        }
    }
}
