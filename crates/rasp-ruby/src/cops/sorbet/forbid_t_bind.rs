use super::assertion::is_statement_correctable;
use super::extension_rule::is_statement;
use super::rbs_type::rbs_type;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["bind"],
    autocorrect: true,
    make: |_| Box::new(ForbidTBind),
    ..CopDef::new("Sorbet/ForbidTBind")
};

crate::patterns! {
    ASSERTION = r"(send (const {nil? cbase} :T) :bind _ _)";
}

struct ForbidTBind;

impl<'a> Cop<'a> for ForbidTBind {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ASSERTION.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.bind`.", |fix| {
            if let (Some(value), Some(kind)) = (node.first_argument(), node.last_argument())
                && value.is(Kind::Self_)
                && is_statement(node)
                && is_statement_correctable(cx, node, node)
                && !cx.contains_comment(node)
                && let Some(kind) = rbs_type(kind)
            {
                fix.replace(node, format!("#: self as {kind}"));
            }
        });
    }
}
