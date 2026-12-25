use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::is_allowed_by_comments;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::CaseMatch],
    min_ruby: 27,
    make: |_| Box::new(EmptyInPattern),
    ..CopDef::new("Lint/EmptyInPattern")
};

struct EmptyInPattern;

impl<'a> Cop<'a> for EmptyInPattern {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for branch in node.in_pattern_branches() {
            if branch.body().is_none() && !is_allowed_by_comments(cx, branch) {
                cx.offense(branch, "Avoid `in` branches without a body.");
            }
        }
    }
}
