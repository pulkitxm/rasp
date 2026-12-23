use super::preference::{Preference, is_bare_hash, is_movable, message_argument, receiver_source};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

pub(super) struct TargetRule {
    pub(super) targets: &'static [&'static str],
    pub(super) preferred: &'static str,
    pub(super) is_inverse: bool,
}

impl TargetRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let call = node.first_argument()?;
        if !call.is_call() || !call.is_method_in(self.targets) {
            return None;
        }
        let argument = call.first_argument()?;
        let mut arguments = [receiver_source(call), argument.source()];
        if self.is_inverse {
            arguments.reverse();
        }
        let message = message_argument(node);
        Preference {
            method: self.preferred,
            replaced: call.range(),
            arguments: arguments.join(", "),
            message,
            is_equivalent: call.is(Kind::Send)
                && call.arguments().len() == 1
                && is_movable(argument, message)
                && !(self.is_inverse && is_bare_hash(argument)),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for TargetRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
