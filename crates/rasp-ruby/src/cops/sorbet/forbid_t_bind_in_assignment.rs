use super::assertion::is_assigned;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["bind"],
    autocorrect: true,
    make: |_| Box::new(ForbidTBindInAssignment),
    ..CopDef::new("Sorbet/ForbidTBindInAssignment")
};

crate::patterns! {
    BIND = r"(send (const nil? :T) :bind _ _)";
}

const MESSAGE: &str =
    "Do not assign the result of `T.bind`; it also changes the type of its first argument.";

struct ForbidTBindInAssignment;

impl<'a> Cop<'a> for ForbidTBindInAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_assigned(node) && BIND.matches(node) {
            cx.add(node, MESSAGE, |fix| {
                if let Some(selector) = node.loc_selector() {
                    fix.replace(selector, "cast");
                }
            });
        }
    }
}
