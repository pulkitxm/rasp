use super::preference::{Preference, message_argument, receiver_source};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

pub(super) struct EmptyRule {
    pub(super) preferred: &'static str,
}

impl EmptyRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let call = node.first_argument()?;
        if !call.is_method("empty?") || call.has_arguments() {
            return None;
        }
        Preference {
            method: self.preferred,
            replaced: call.range(),
            arguments: receiver_source(call).to_owned(),
            message: message_argument(node),
            is_equivalent: call.is(Kind::Send) && (call.receiver().is_some() || !cx.keeps_code()),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for EmptyRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
