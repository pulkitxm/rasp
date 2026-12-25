use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub fn check_empty_parameter<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    message: &str,
    fix: impl FnOnce(&mut Corrector<'a>, Node<'a>),
) {
    if let Some(args) = node.args_node()
        && node.is(Kind::Block)
        && args.child_count() == 0
        && args.expr().is_some()
    {
        cx.add(args, message, |corrector| fix(corrector, args));
    }
}
