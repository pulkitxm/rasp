use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::is_comment_line;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    make: |_| Box::new(SuppressedException),
    ..CopDef::new("Lint/SuppressedException")
};

struct SuppressedException;

fn has_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.ancestors()
        .find(|n| n.is(Kind::Kwbegin) || n.is_any_def() || n.is_any_block())
        .is_some_and(|ancestor| {
            let end = ancestor
                .loc_end()
                .map_or_else(|| ancestor.last_line(), |end| end.line());
            (node.first_line() + 1..=end).any(|line| is_comment_line(cx.line(line)))
        })
}

impl<'a> Cop<'a> for SuppressedException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(body) = node.body()
            && (!body.is(Kind::Nil) || cx.config.truthy("AllowNil"))
        {
            return;
        }
        if !(cx.config.truthy("AllowComments") && has_comment(cx, node)) {
            cx.offense(node, "Do not suppress exceptions.");
        }
    }
}
