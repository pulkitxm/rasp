use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(ElseLayout),
    ..CopDef::new("Lint/ElseLayout")
};

struct ElseLayout;

fn check<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(branch), Some(keyword)) = (node.else_branch(), node.loc_else()) else {
        return;
    };
    if !keyword.is("else") {
        if node.is_if() {
            check(cx, branch);
        }
        return;
    }
    let first = if branch.is(Kind::Begin) {
        branch.node(0)
    } else {
        Some(branch)
    };
    let Some(first) = first.filter(|first| first.first_line() == keyword.line()) else {
        return;
    };
    cx.add(
        first,
        "Odd `else` layout detected. Did you mean to use `elsif`?",
        |fix| {
            fix.insert_after(keyword, "\n");
            fix.replace(
                cx.range(keyword.end_pos(), first.begin_pos()),
                spaces(node.column() + cx.indentation_width()),
            );
        },
    );
}

impl<'a> Cop<'a> for ElseLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_else_begin = node.else_branch().is_some_and(|b| b.is(Kind::Begin));
        if !node.is_ternary() && (!node.is_then() || is_else_begin) && !node.is_single_line() {
            check(cx, node);
        }
    }
}
