use super::preference::{Preference, is_movable};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

crate::patterns! {
    EXISTS = r"(send nil? _ (send (const _ :File) {:exist? :exists?} $_) ...)";
    CORE_CLASS = r"(send (const {nil? cbase} :File) ...)";
}

pub(super) struct PathRule {
    pub(super) preferred: &'static str,
}

impl PathRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let path = EXISTS.captures(node)?[0].node()?;
        let arguments = node.arguments();
        let first = *arguments.first()?;
        let message = arguments.get(1).copied();
        let has_own_names = || node.ancestors().any(|outer| outer.is(Kind::Module));
        let is_core_class = CORE_CLASS.matches(first) && !(cx.keeps_code() && has_own_names());
        let preference = Preference {
            method: self.preferred,
            replaced: first.range(),
            arguments: path.source().to_owned(),
            message,
            is_equivalent: is_core_class && is_movable(path, message),
        };
        if node.is_parenthesized() {
            return preference.report(node, cx);
        }
        let call = format!("{} {}", preference.method, preference.all_arguments());
        preference.report_call(node, cx, &call, |fix| {
            fix.replace(preference.replaced, &preference.arguments);
        })
    }
}

impl<'a> Cop<'a> for PathRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
