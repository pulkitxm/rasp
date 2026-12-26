use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    make: |_| Box::new(AssertWithExpectedArgument),
    ..CopDef::new("Minitest/AssertWithExpectedArgument")
};

struct AssertWithExpectedArgument;

fn is_message(argument: Node<'_>) -> bool {
    argument.is_any(&[Kind::Str, Kind::Dstr]) || ["message", "msg"].contains(&argument.source())
}

impl<'a> Cop<'a> for AssertWithExpectedArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let [expected, actual] = node.arguments()[..]
            && node.receiver().is_none()
            && !is_message(actual)
        {
            let (expected, actual) = (expected.source(), actual.source());
            let message = format!("Did you mean to use `assert_equal({expected}, {actual})`?");
            cx.offense(node, message);
        }
    }
}
