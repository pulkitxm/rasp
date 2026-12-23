use super::preference::{Preference, message_argument, receiver_source};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

pub(super) struct PredicateRule {
    pub(super) preferred: &'static str,
}

const PREDICATES: &[&str] = &[
    "absolute?",
    "all?",
    "alive?",
    "any?",
    "ascii_only?",
    "closed?",
    "directory?",
    "empty?",
    "eof?",
    "even?",
    "exist?",
    "exited?",
    "file?",
    "finite?",
    "frozen?",
    "integer?",
    "lambda?",
    "locked?",
    "nan?",
    "negative?",
    "nil?",
    "none?",
    "odd?",
    "one?",
    "positive?",
    "readable?",
    "real?",
    "relative?",
    "root?",
    "success?",
    "valid_encoding?",
    "writable?",
    "zero?",
];

fn is_method_of_ruby(call: Node<'_>) -> bool {
    call.receiver().is_some() && call.is_method_in(PREDICATES)
}

impl PredicateRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let call = node.first_argument()?;
        if call.is_any_block() || !call.is_predicate_method() || call.has_arguments() {
            return None;
        }
        Preference {
            method: self.preferred,
            replaced: call.range(),
            arguments: format!("{}, :{}", receiver_source(call), call.method_name()),
            message: message_argument(node),
            is_equivalent: call.is(Kind::Send)
                && !call.is_method("block_given?")
                && (is_method_of_ruby(call) || !cx.keeps_code()),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for PredicateRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
