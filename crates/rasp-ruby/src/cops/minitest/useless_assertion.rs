use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "assert",
        "refute",
        "assert_nil",
        "refute_nil",
        "assert_not",
        "assert_empty",
        "refute_empty",
        "assert_equal",
        "refute_equal",
        "assert_in_delta",
        "refute_in_delta",
        "assert_in_epsilon",
        "refute_in_epsilon",
        "assert_same",
        "refute_same",
        "assert_includes",
        "refute_includes",
        "assert_silent",
    ],
    make: |_| Box::new(UselessAssertion),
    ..CopDef::new("Minitest/UselessAssertion")
};

const WITH_BODY: &[Kind] = &[
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::Class,
    Kind::Sclass,
    Kind::When,
    Kind::InPattern,
    Kind::Resbody,
    Kind::For,
    Kind::While,
    Kind::Until,
];

struct UselessAssertion;

fn is_empty_literal(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Str => node.str_value() == Some(""),
        Kind::Array | Kind::Hash => node.child_count() == 0,
        _ => false,
    }
}

fn is_same_value(expected: Node<'_>, actual: Node<'_>) -> bool {
    let is_variable = |node: Node<'_>| node.kind().is_variable();
    expected.source() == actual.source()
        && ((is_variable(expected) && is_variable(actual))
            || (is_empty_literal(expected) && is_empty_literal(actual)))
}

fn is_useless(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    let expected = arguments.first().copied();
    let actual = arguments.get(1).copied();
    match node.method_name() {
        "assert_silent" => node
            .parent()
            .is_some_and(|parent| parent.is_any(WITH_BODY) && parent.body().is_none()),
        "assert_includes" | "refute_includes" => expected.is_some_and(is_empty_literal),
        "assert" | "refute" | "assert_nil" | "refute_nil" | "assert_not" | "assert_empty"
        | "refute_empty" => {
            let is_literal = |value: Node<'_>| value.is_literal() && !value.is(Kind::Xstr);
            actual.is_none() && expected.is_some_and(is_literal)
        }
        _ => expected
            .zip(actual)
            .is_some_and(|(expected, actual)| is_same_value(expected, actual)),
    }
}

impl<'a> Cop<'a> for UselessAssertion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_none() && is_useless(node) {
            cx.offense(node, "Useless assertion detected.");
        }
    }
}
