use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::call::{
    arguments_range, block_range, has_heredoc, is_own, only_argument, range_from_dot,
};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;
use crate::source::Range;

const TRUTHY: &[&str] = &["be_truthy", "a_truthy_value"];
const FALSEY: &[&str] = &["be_falsey", "be_falsy", "a_falsey_value", "a_falsy_value"];

fn boolean_of(cx: &Cx<'_>, matcher: Node<'_>) -> Option<bool> {
    if is_own(matcher, TRUTHY) || is_own(matcher, FALSEY) {
        return (!matcher.has_arguments()).then(|| matcher.is_method_in(TRUTHY));
    }
    if cx.config.truthy("Strict") || !is_own(matcher, &["be", "eq", "eql", "equal"]) {
        return None;
    }
    match only_argument(matcher)?.kind() {
        Kind::True => Some(true),
        Kind::False => Some(false),
        _ => None,
    }
}

fn matcher_name(predicate: &str) -> String {
    let stem = predicate.strip_suffix('?').unwrap_or(predicate);
    match predicate {
        "is_a?" => "be_a".to_owned(),
        "instance_of?" => "be_an_instance_of".to_owned(),
        "include?" | "respond_to?" => stem.to_owned(),
        "exist?" | "exists?" => "exist".to_owned(),
        _ => stem
            .strip_prefix("has_")
            .map_or_else(|| format!("be_{stem}"), |rest| format!("have_{rest}")),
    }
}

const WITH_ANOTHER_MATCHER: &[&str] = &[
    "a?",
    "an?",
    "falsey?",
    "falsy?",
    "has_attributes?",
    "has_received?",
    "truthy?",
    "within?",
];

fn predicate_of(expect: Node<'_>) -> Option<Node<'_>> {
    let actual = only_argument(expect)?;
    let call = actual
        .send_node()
        .filter(|_| actual.is(Kind::Block))
        .unwrap_or(actual);
    let is_predicate = call.is(Kind::Send)
        && call.receiver().is_some()
        && call.method_name().ends_with('?')
        && !(call.is_method("respond_to?") && call.arguments().len() > 1);
    is_predicate.then_some(call)
}

fn takes_message_as_argument(node: Node<'_>, predicate: Node<'_>) -> bool {
    let has_do_block =
        !node.is_parenthesized() && predicate.parent().is_some_and(|block| block.is_keywords());
    let has_open_arguments = predicate.has_arguments() && !predicate.is_parenthesized();
    node.arguments().len() > 1 && (has_do_block || has_open_arguments)
}

pub fn check_inflected<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    let predicate = predicate_of(expect)?;
    let matcher = node
        .first_argument()
        .filter(|_| node.is_method_in(RUNNERS))?;
    let boolean = boolean_of(cx, matcher)?;
    let name = matcher_name(predicate.method_name());
    let message = format!(
        "Prefer using `{name}` matcher over `{}`.",
        predicate.method_name()
    );
    let selector = node.loc_selector()?;
    let called = range_from_dot(predicate)?;
    let arguments = arguments_range(predicate)?;
    let block = block_range(predicate);
    cx.add(node, message, |fix| {
        let runner = if boolean == node.is_method("to") {
            "to"
        } else {
            "not_to"
        };
        let block_source = block.map_or("", Range::source);
        let is_far_from_heredoc =
            has_heredoc(expect) && expect.first_line() != matcher.first_line();
        let is_another = cx.keeps_code() && predicate.is_method_in(WITH_ANOTHER_MATCHER);
        if is_another || is_far_from_heredoc || takes_message_as_argument(node, predicate) {
            return;
        }
        fix.remove(called);
        if let Some(block) = block {
            fix.remove(block);
        }
        fix.replace(selector, runner);
        fix.replace(
            matcher,
            format!("{name}{}{block_source}", arguments.source()),
        );
    });
    Some(())
}
