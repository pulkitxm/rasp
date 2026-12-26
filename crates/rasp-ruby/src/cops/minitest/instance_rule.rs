use super::preference::{Preference, first_two_arguments};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::cops::shared::plain_value::is_plain_value;

crate::patterns! {
    INSTANCE = r"(send nil? {:assert :refute} (send $_ :instance_of? $const) _?)";
    CLASS = r"(send nil? {:assert_equal :refute_equal} $const (send $_ :class) _?)";
}

pub(super) struct InstanceRule {
    pub(super) preferred: &'static str,
}

impl InstanceRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let arguments = node.arguments();
        let (class, object, replaced, message) = if let Some(found) = INSTANCE.captures(node) {
            let range = arguments.first()?.range();
            (found[1].node()?, found[0].node()?, range, arguments.get(1))
        } else {
            let found = CLASS.captures(node)?;
            let range = first_two_arguments(node)?;
            (found[0].node()?, found[1].node()?, range, arguments.get(2))
        };
        let is_same = if INSTANCE.matches(node) {
            is_plain_value(class) && is_plain_value(object)
        } else {
            node.is_method("assert_equal")
        };
        Preference {
            method: self.preferred,
            replaced,
            arguments: format!("{}, {}", class.source(), object.source()),
            message: message.copied(),
            is_equivalent: is_same || !cx.keeps_code(),
        }
        .report(node, cx)
    }
}

impl<'a> Cop<'a> for InstanceRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
