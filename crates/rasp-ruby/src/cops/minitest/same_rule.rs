use super::preference::{Preference, first_two_arguments, is_movable};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::source::Range;

crate::patterns! {
    EQUAL = r"(send nil? {:assert :refute} (send $_ :equal? $_) _?)";
    OBJECT_ID = r"(send nil? {:assert_equal :refute_equal} (send $_ :object_id) (send $_ :object_id) _?)";
}

pub(super) struct SameRule {
    pub(super) preferred: &'static str,
}

fn object_id_call(call: Node<'_>) -> Option<Range<'_>> {
    Some(call.loc_dot()?.join(call.loc_selector()?))
}

impl SameRule {
    fn preference<'a>(
        &self,
        replaced: Range<'a>,
        (expected, actual): (Node<'a>, Node<'a>),
        message: Option<Node<'a>>,
    ) -> Preference<'a> {
        Preference {
            method: self.preferred,
            replaced,
            arguments: format!("{}, {}", expected.source(), actual.source()),
            message,
            is_equivalent: is_movable(actual, message),
        }
    }

    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let arguments = node.arguments();
        let first = *arguments.first()?;
        if let Some(found) = EQUAL.captures(node) {
            let objects = (found[0].node()?, found[1].node()?);
            let message = arguments.get(1).copied();
            return self
                .preference(first.range(), objects, message)
                .report(node, cx);
        }
        let found = OBJECT_ID.captures(node)?;
        let calls = [first, *arguments.get(1)?];
        let removed = [object_id_call(calls[0])?, object_id_call(calls[1])?];
        let mut preference = self.preference(
            first_two_arguments(node)?,
            (found[0].node()?, found[1].node()?),
            arguments.get(2).copied(),
        );
        preference.is_equivalent = !calls.iter().any(|call| call.is_parenthesized_call());
        preference.report_with(node, cx, |fix| {
            for range in removed {
                fix.remove(range);
            }
        })
    }
}

impl<'a> Cop<'a> for SameRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
