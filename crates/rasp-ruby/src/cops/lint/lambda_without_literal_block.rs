use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["lambda"],
    autocorrect: true,
    make: |_| Box::new(LambdaWithoutLiteralBlock),
    ..CopDef::new("Lint/LambdaWithoutLiteralBlock")
};

struct LambdaWithoutLiteralBlock;

const MSG: &str =
    "lambda without a literal block is deprecated; use the proc without lambda instead.";

fn is_symbol_proc(node: Node<'_>, argument: Node<'_>) -> bool {
    node.receiver().is_none()
        && node.child_count() == 3
        && argument.is(Kind::BlockPass)
        && argument.node(0).is_some_and(|name| name.is(Kind::Sym))
}

fn is_unsafe_to_unwrap<'a>(cx: &Cx<'a>, node: Node<'a>, argument: Node<'a>) -> bool {
    node.is_multiline()
        && cx.tokens_within(node).iter().any(|token| {
            !argument.range().contains(token.range(cx.src))
                && (token.is_comment() || token.is("tSTRING_END"))
        })
}

impl<'a> Cop<'a> for LambdaWithoutLiteralBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(argument) = node.first_argument() else {
            return;
        };
        if node.parent().is_some_and(|parent| parent.is(Kind::Block))
            || is_symbol_proc(node, argument)
        {
            return;
        }
        cx.add(node, MSG, |fix| {
            if !is_unsafe_to_unwrap(cx, node, argument) {
                let source = argument.source();
                fix.replace(node, source.strip_prefix('&').unwrap_or(source));
            }
        });
    }
}
