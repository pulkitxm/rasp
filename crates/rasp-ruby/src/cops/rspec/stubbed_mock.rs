use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::{EXPECTATIONS, Language};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to"],
    make: |_| Box::new(StubbedMock),
    ..CopDef::new("RSpec/StubbedMock")
};

struct StubbedMock;

const RESPONSES: &[&str] = &[
    "and_return",
    "and_raise",
    "and_throw",
    "and_yield",
    "and_call_original",
    "and_wrap_original",
];
const RECEIVING: &[&str] = &["receive", "receive_message_chain"];

fn is_constrained(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("with")
        && node
            .receiver()
            .is_some_and(|receive| is_own(receive, &["receive"]))
}

fn is_message_expectation(node: Node<'_>) -> bool {
    is_own(node, RECEIVING) || is_constrained(node)
}

fn has_response(matcher: Node<'_>) -> bool {
    if matcher.is(Kind::Block) {
        return matcher.arguments().is_empty()
            && matcher.send_node().is_some_and(is_message_expectation);
    }
    let last = matcher.last_argument();
    let ends_with = |kind| last.is_some_and(|last| last.is(kind));
    let is_answered = matcher.is(Kind::Send)
        && matcher.is_method_in(RESPONSES)
        && only_argument(matcher).is_some()
        && matcher.receiver().is_some_and(is_message_expectation);
    is_answered
        || (is_message_expectation(matcher) && ends_with(Kind::BlockPass))
        || (is_own(matcher, &["receive_message_chain"]) && ends_with(Kind::Hash))
        || (is_own(matcher, &["receive_messages"])
            && ends_with(Kind::Hash)
            && only_argument(matcher).is_some())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expectation = node
        .receiver()
        .filter(|expectation| Language::of(cx).is_own_call(*expectation, EXPECTATIONS))?;
    if has_response(only_argument(node)?) {
        let method = expectation.method_name();
        let replacement = match method {
            "expect" => "`allow`",
            "is_expected" => "`allow(subject)`",
            "expect_any_instance_of" => "`allow_any_instance_of`",
            _ => "an allow statement",
        };
        let message = format!("Prefer {replacement} over `{method}` when configuring a response.");
        cx.offense(expectation, message);
    }
    Some(())
}

impl<'a> Cop<'a> for StubbedMock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
