use super::assertion::{assignment_or_self, is_statement_correctable, replace_statement};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["absurd"],
    autocorrect: true,
    make: |_| Box::new(ForbidTAbsurd),
    ..CopDef::new("Sorbet/ForbidTAbsurd")
};

crate::patterns! {
    ASSERTION = r"(send (const nil? :T) :absurd _)";
}

struct ForbidTAbsurd;

impl<'a> Cop<'a> for ForbidTAbsurd {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ASSERTION.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.absurd`.", |fix| {
            let statement = inline_else(node).unwrap_or_else(|| assignment_or_self(node));
            if let Some(value) = node.first_argument()
                && is_statement_correctable(cx, node, statement)
            {
                replace_statement(cx, fix, node, value, "absurd");
            }
        });
    }
}

fn else_branch(parent: Node<'_>) -> Option<Node<'_>> {
    if parent.is(Kind::If) && parent.is_unless() {
        parent.node(1)
    } else {
        parent.last_child().node()
    }
}

fn inline_else(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node
        .parent()
        .filter(|parent| parent.is_any(&[Kind::Case, Kind::If]))?;
    let keyword = parent.loc_else()?;
    let is_inline = else_branch(parent)?.same(node)
        && keyword.is("else")
        && keyword.line() == node.first_line();
    is_inline.then_some(parent)
}
