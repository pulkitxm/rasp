use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::AllCops;
use crate::directive::Directive;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(EmptyBlock),
    ..CopDef::new("Lint/EmptyBlock")
};

struct EmptyBlock;

fn has_allowed_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    cx.contains_comment(node)
        && cx.comment_at_line(node.first_line()).is_none_or(|comment| {
            let directive = Directive::new(comment);
            !directive.is_disabled()
                || !directive
                    .cop_names(&AllCops)
                    .iter()
                    .any(|name| name == cx.def.name)
        })
}

impl<'a> Cop<'a> for EmptyBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.body().is_some()
            || (cx.config.truthy("AllowEmptyLambdas") && node.is_lambda_or_proc())
            || (cx.config.truthy("AllowComments") && has_allowed_comment(cx, node))
        {
            return;
        }
        cx.offense(node, "Empty block detected.");
    }
}
