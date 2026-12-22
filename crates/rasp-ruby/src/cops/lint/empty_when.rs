use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::is_allowed_by_comments;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    make: |_| Box::new(EmptyWhen),
    ..CopDef::new("Lint/EmptyWhen")
};

struct EmptyWhen;

impl<'a> Cop<'a> for EmptyWhen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for branch in node.when_branches() {
            if branch.body().is_none() && !is_allowed_by_comments(cx, branch) {
                cx.offense(branch, "Avoid `when` branches without a body.");
            }
        }
    }
}
