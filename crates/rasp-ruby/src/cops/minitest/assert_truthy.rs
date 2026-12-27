use super::preference::{Preference, first_two_arguments, is_single_value};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_equal"],
    autocorrect: true,
    make: |_| Box::new(AssertTruthy),
    ..CopDef::new("Minitest/AssertTruthy")
};

crate::patterns! {
    EQUAL_TRUE = r"(send nil? :assert_equal true $_ ...)";
}

struct AssertTruthy;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let actual = EQUAL_TRUE.captures(node)?[0].node()?;
    Preference {
        method: "assert",
        replaced: first_two_arguments(node)?,
        arguments: actual.source().to_owned(),
        message: node.arguments().get(2).copied(),
        is_equivalent: is_single_value(actual),
    }
    .report(node, cx)
}

impl<'a> Cop<'a> for AssertTruthy {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
