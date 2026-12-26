use super::preference::{Preference, first_two_arguments, is_single_value};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_equal", "assert"],
    autocorrect: true,
    make: |_| Box::new(RefuteFalse),
    ..CopDef::new("Minitest/RefuteFalse")
};

crate::patterns! {
    EQUAL_FALSE = r"(send nil? :assert_equal false $_ ...)";
    NEGATED = r"(send nil? :assert (send $_ :!) ...)";
}

struct RefuteFalse;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let arguments = node.arguments();
    let (actual, replaced, message) = if let Some(found) = NEGATED.captures(node) {
        let range = arguments.first()?.range();
        (found[0].node()?, range, arguments.get(1))
    } else {
        let actual = EQUAL_FALSE.captures(node)?[0].node()?;
        (actual, first_two_arguments(node)?, arguments.get(2))
    };
    Preference {
        method: "refute",
        replaced,
        arguments: actual.source().to_owned(),
        message: message.copied(),
        is_equivalent: is_single_value(actual),
    }
    .report(node, cx)
}

impl<'a> Cop<'a> for RefuteFalse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
