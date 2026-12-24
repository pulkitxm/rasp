use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(SafeNavigationWithEmpty),
    ..CopDef::new("Lint/SafeNavigationWithEmpty")
};

struct SafeNavigationWithEmpty;

impl<'a> Cop<'a> for SafeNavigationWithEmpty {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(condition) = node.condition().filter(|condition| {
            condition.is(Kind::Csend) && condition.is_method("empty?") && !condition.has_arguments()
        }) else {
            return;
        };
        let Some(receiver) = condition.receiver().filter(|n| !n.is(Kind::Csend)) else {
            return;
        };
        let message = "Avoid calling `empty?` with the safe navigation operator in conditionals.";
        let source = receiver.source();
        cx.add(condition, message, |fix| {
            fix.replace(condition, format!("{source} && {source}.empty?"));
        });
    }
}
