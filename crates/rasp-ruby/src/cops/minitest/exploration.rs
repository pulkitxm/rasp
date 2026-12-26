use crate::ast::Node;
use crate::cops::shared::visibility_help::is_non_public;
use crate::kind::Kind;
use crate::source::Range;

pub(super) const VALUE_MATCHERS: &[&str] = &[
    "must_be_empty",
    "must_equal",
    "must_be_close_to",
    "must_be_within_delta",
    "must_be_within_epsilon",
    "must_include",
    "must_be_instance_of",
    "must_be_kind_of",
    "must_match",
    "must_be_nil",
    "must_be",
    "must_respond_to",
    "must_be_same_as",
    "path_must_exist",
    "path_wont_exist",
    "wont_be_empty",
    "wont_equal",
    "wont_be_close_to",
    "wont_be_within_delta",
    "wont_be_within_epsilon",
    "wont_include",
    "wont_be_instance_of",
    "wont_be_kind_of",
    "wont_match",
    "wont_be_nil",
    "wont_be",
    "wont_respond_to",
    "wont_be_same_as",
];

pub(super) const BLOCK_MATCHERS: &[&str] = &[
    "must_output",
    "must_pattern_match",
    "must_raise",
    "must_be_silent",
    "must_throw",
    "wont_pattern_match",
];

pub(super) const LIFECYCLE_HOOKS: &[&str] = &[
    "before_setup",
    "setup",
    "after_setup",
    "before_teardown",
    "teardown",
    "after_teardown",
];

pub(super) fn is_test_class(class: Node<'_>) -> bool {
    class.node(1).is_some()
        && class
            .node(0)
            .is_some_and(|name| name.source().ends_with("Test"))
}

pub(super) fn is_test_method(definition: Node<'_>) -> bool {
    is_named_like_test(definition) && !is_non_public(definition)
}

pub(super) fn is_named_like_test(definition: Node<'_>) -> bool {
    definition.method_name().starts_with("test_") && !definition.has_arguments()
}

fn is_test_block(block: Node<'_>) -> bool {
    block.is(Kind::Block) && block.is_method_in(&["test", "it"])
}

pub(super) fn is_test_case(node: Node<'_>) -> bool {
    let is_test = is_test_block(node) || (node.is(Kind::Def) && is_test_method(node));
    is_test && node.ancestor_of(&[Kind::Class]).is_some_and(is_test_class)
}

pub(super) fn test_cases(class: Node<'_>) -> Vec<Node<'_>> {
    test_cases_of(class, is_test_method)
}

pub(super) fn test_cases_of<'a>(
    class: Node<'a>,
    is_test_method: fn(Node<'a>) -> bool,
) -> Vec<Node<'a>> {
    let mut cases = methods(class);
    cases.retain(|method| is_test_method(*method));
    let mut stack = vec![class];
    while let Some(node) = stack.pop() {
        if is_test_block(node) {
            cases.push(node);
        }
        if !node.is_any_def() {
            stack.extend(node.child_nodes().rev());
        }
    }
    cases
}

pub(super) fn methods(class: Node<'_>) -> Vec<Node<'_>> {
    let Some(body) = class.body() else {
        return Vec::new();
    };
    if body.is(Kind::Def) {
        return vec![body];
    }
    let definitions = body.child_nodes().filter(|child| child.is(Kind::Def));
    definitions.collect()
}

pub(super) fn is_lifecycle_hook(definition: Node<'_>) -> bool {
    definition.is(Kind::Def) && definition.is_method_in(LIFECYCLE_HOOKS)
}

pub(super) fn assertions(definition: Node<'_>) -> Vec<Node<'_>> {
    let Some(body) = definition.body() else {
        return Vec::new();
    };
    let calls: Vec<_> = if body.is(Kind::Send) {
        vec![body]
    } else {
        body.child_nodes().collect()
    };
    let mut assertions = calls;
    assertions.retain(|call| call.is(Kind::Send) && is_assertion(*call));
    assertions
}

pub(super) fn is_assertion(node: Node<'_>) -> bool {
    if node.kind().is_assignment() {
        return node.expression().is_some_and(is_assertion);
    }
    let name = node.method_name();
    let has_prefix = name.starts_with("assert") || name.starts_with("refute");
    (node.is(Kind::Send) || node.is_any_block())
        && ((has_prefix && node.receiver().is_none())
            || name == "flunk"
            || VALUE_MATCHERS.contains(&name)
            || BLOCK_MATCHERS.contains(&name))
}

pub(super) fn fills_its_lines(range: Range<'_>) -> bool {
    let line_end = range.src.line_end(range.last_line());
    let rest = range.src.slice(range.end_pos(), line_end).trim_start();
    range.begins_its_line() && (rest.is_empty() || rest.starts_with('#'))
}
