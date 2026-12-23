use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::move_node::move_after;
use crate::cops::rspec::scope::body_statements;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ScatteredLet),
    ..CopDef::new("RSpec/ScatteredLet")
};

struct ScatteredLet;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group_with_body(node) {
        return;
    }
    let mut group_end: Option<Node<'a>> = None;
    let (mut is_scattered, mut is_after_hook) = (false, false);
    for child in body_statements(node) {
        if !language.is_let(child) {
            is_scattered |= group_end.is_some();
            is_after_hook |= group_end.is_some() && language.is_hook(child);
            continue;
        }
        let Some(last) = group_end.filter(|_| is_scattered) else {
            group_end = Some(child);
            continue;
        };
        let message = "Group all let/let! blocks in the example group together.";
        cx.add(child, message, |fix| {
            if !(is_after_hook && child.is_method("let!")) {
                move_after(cx, fix, child, last);
            }
        });
    }
}

impl<'a> Cop<'a> for ScatteredLet {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
