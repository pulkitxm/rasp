use super::preference::{Preference, first_two_arguments, is_single_value};
use crate::ast::Node;
use crate::cop::{Cop, Cx};

crate::patterns! {
    EQUAL = r"(send nil? {:assert_equal :refute_equal} nil $_ ...)";
    IS_NIL = r"(send nil? {:assert :refute} (send $_ :nil?) ...)";
    PREDICATE = r"(send nil? {:assert_predicate :refute_predicate} $_ (sym :nil?) ...)";
}

pub(super) struct NilRule {
    pub(super) preferred: &'static str,
}

impl NilRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        if let Some(found) = IS_NIL.captures(node) {
            return self.check_call(node, found[0].node()?, cx);
        }
        let found = EQUAL.captures(node).or_else(|| PREDICATE.captures(node))?;
        let actual = found[0].node()?;
        Preference {
            method: self.preferred,
            replaced: first_two_arguments(node)?,
            arguments: actual.source().to_owned(),
            message: node.arguments().get(2).copied(),
            is_equivalent: is_single_value(actual),
        }
        .report(node, cx)
    }

    fn check_call<'a>(&self, node: Node<'a>, actual: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let call = node.first_argument()?;
        let (dot, name) = (call.loc_dot()?, call.loc_selector()?);
        Preference {
            method: self.preferred,
            replaced: call.range(),
            arguments: actual.source().to_owned(),
            message: node.arguments().get(1).copied(),
            is_equivalent: !call.is_parenthesized_call(),
        }
        .report_with(node, cx, |fix| {
            fix.remove(dot);
            fix.remove(name);
        })
    }
}

impl<'a> Cop<'a> for NilRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
