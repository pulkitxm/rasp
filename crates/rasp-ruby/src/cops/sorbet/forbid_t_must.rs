use super::assertion::{assignment_or_self, is_statement_correctable, replace_statement};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["must"],
    autocorrect: true,
    make: |_| Box::new(ForbidTMust),
    ..CopDef::new("Sorbet/ForbidTMust")
};

crate::patterns! {
    ASSERTION = r"(send (const nil? :T) :must _)";
}

struct ForbidTMust;

impl<'a> Cop<'a> for ForbidTMust {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ASSERTION.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.must`.", |fix| {
            if let Some(value) = node.first_argument()
                && !ASSERTION.matches(value)
                && is_statement_correctable(cx, node, assignment_or_self(node))
            {
                replace_statement(cx, fix, node, value, "as !nil");
            }
        });
    }
}
