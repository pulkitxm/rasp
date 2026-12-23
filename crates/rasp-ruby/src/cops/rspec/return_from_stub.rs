use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{
    ends_with_stub, has_heredoc, is_never_called, is_own, is_plain_stub, only_argument,
};
use crate::cops::rspec::literal::{is_immutable, is_recursive_literal_or_const};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(ReturnFromStub),
    ..CopDef::new("RSpec/ReturnFromStub")
};

struct ReturnFromStub;

fn is_dynamic(value: Node<'_>) -> bool {
    !is_recursive_literal_or_const(value)
}

fn has_block(call: Node<'_>) -> bool {
    call.is_any_block()
        || call
            .last_argument()
            .is_some_and(|last| last.is(Kind::BlockPass))
}

fn is_called_with_block(call: Node<'_>) -> bool {
    call.parent().is_some_and(|parent| {
        parent.is_any_block() && parent.send_node().is_some_and(|sent| sent.same(call))
    })
}

fn check_calls<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !node.is_method("and_return") || !has_stub_with_message(node) {
        return None;
    }
    let calls = node
        .each_node()
        .filter(|call| call.is(Kind::Send) && call.is_method("and_return"));
    for call in calls {
        let Some(value) = only_argument(call).filter(|value| !is_dynamic(*value)) else {
            continue;
        };
        let range = call
            .receiver()
            .map(|receiver| receiver.range().end().with_end(call.end_pos()));
        cx.add(
            call.loc_selector()?,
            "Use block for static values.",
            |fix| {
                let keeps_result =
                    is_immutable(cx, value) && call.receiver().is_some_and(is_plain_stub);
                let is_possible = (keeps_result || !cx.keeps_code())
                    && !has_heredoc(value)
                    && !is_called_with_block(call)
                    && !call.receiver().is_some_and(has_block);
                let Some(range) = range.filter(|_| is_possible) else {
                    return;
                };
                if value.is(Kind::Hash) && !value.is_braces() {
                    fix.replace(range, format!(" {{ {{ {} }} }}", value.source()));
                } else {
                    fix.replace(range, format!(" {{ {} }}", value.source()));
                }
            },
        );
    }
    Some(())
}

fn has_stub_with_message(node: Node<'_>) -> bool {
    node.each_node()
        .any(|call| is_own(call, &["receive"]) && only_argument(call).is_some())
}

fn check_block<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| has_stub_with_message(*call))?;
    let body = node.body();
    if body.is_some_and(is_dynamic) {
        return None;
    }
    let is_one_value = body.is_none_or(|body| {
        !has_heredoc(body) && (!body.is(Kind::Begin) || body.is_parenthesized())
    });
    let value = body.map_or("nil", Node::source);
    cx.add(
        node.loc_begin()?,
        "Use `and_return` for static values.",
        |fix| {
            let keeps_result = body.is_none_or(|body| is_immutable(cx, body))
                && is_plain_stub(call)
                && node.arguments().is_empty()
                && !is_never_called(node);
            if is_one_value && ends_with_stub(call) && (keeps_result || !cx.keeps_code()) {
                fix.replace(node, format!("{}.and_return({value})", call.source()));
            }
        },
    );
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    match (node.kind(), cx.style()) {
        (Kind::Send, "block") => check_calls(node, cx),
        (Kind::Block, "and_return") => check_block(node, cx),
        _ => None,
    }
}

impl<'a> Cop<'a> for ReturnFromStub {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
