use super::preference::loses_comment;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "assert",
        "assert_empty",
        "assert_equal",
        "assert_in_delta",
        "assert_in_epsilon",
        "assert_includes",
        "assert_instance_of",
        "assert_kind_of",
        "assert_match",
        "assert_nil",
        "assert_operator",
        "assert_path_exists",
        "assert_predicate",
        "assert_respond_to",
        "assert_same",
        "assert_throws",
        "flunk",
        "refute",
        "refute_empty",
        "refute_equal",
        "refute_in_delta",
        "refute_in_epsilon",
        "refute_includes",
        "refute_instance_of",
        "refute_kind_of",
        "refute_match",
        "refute_nil",
        "refute_operator",
        "refute_path_exists",
        "refute_predicate",
        "refute_respond_to",
        "refute_same",
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantMessageArgument),
    ..CopDef::new("Minitest/RedundantMessageArgument")
};

struct RedundantMessageArgument;

fn message_position(assertion: &str) -> usize {
    let name = assertion.split_once('_').map_or("", |(_, name)| name);
    match name {
        _ if assertion == "flunk" => 0,
        "" | "empty" | "nil" | "path_exists" | "throws" => 1,
        "in_delta" | "in_epsilon" | "operator" => 3,
        _ => 2,
    }
}

fn has_trailing_comma(argument: Node<'_>) -> bool {
    let range = argument.range();
    let rest = range
        .src
        .slice(range.end_pos(), range.src.line_end(range.last_line()));
    rest.trim_start().starts_with(',')
}

impl<'a> Cop<'a> for RedundantMessageArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let position = message_position(node.method_name());
        let [others @ .., message] = &arguments[..] else {
            return;
        };
        if node.receiver().is_some() || others.len() != position || !message.is(Kind::Nil) {
            return;
        }
        let is_nil_or_splat = |argument: &Node<'_>| argument.is_any(&[Kind::Nil, Kind::Splat]);
        cx.add(*message, "Remove the redundant message argument.", |fix| {
            let removed = others.last().map_or_else(
                || message.range(),
                |last| message.range().with_begin(last.end_pos()),
            );
            let is_only_message = !others.iter().any(is_nil_or_splat)
                && !loses_comment(cx, removed, None)
                && !(others.is_empty() && has_trailing_comma(*message));
            if is_only_message {
                fix.remove(removed);
            }
        });
    }
}
