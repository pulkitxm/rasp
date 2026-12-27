use super::preference::{Preference, is_movable};
use crate::ast::Node;
use crate::cop::{Cop, Cx};

crate::patterns! {
    EXISTS = r"(send nil? _ (send (const _ :File) {:exist? :exists?} $_) ...)";
    ROOT_CLASS = r"(send (const cbase :File) ...)";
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
        let is_core_class = if cx.keeps_code() {
            ROOT_CLASS.matches(first)
        } else {
            CORE_CLASS.matches(first)
        };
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
