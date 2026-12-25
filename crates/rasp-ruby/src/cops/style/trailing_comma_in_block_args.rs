use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(TrailingCommaInBlockArgs),
    ..CopDef::new("Style/TrailingCommaInBlockArgs")
};

struct TrailingCommaInBlockArgs;

fn last_argument_token<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<&'a Token> {
    let tokens = cx.tokens_within(node);
    let mut pipes = (0..tokens.len()).filter(|&index| tokens[index].kind == "tPIPE");
    let (begin, end) = (pipes.next()?, pipes.next()?);
    tokens[begin + 1..end].last()
}

impl<'a> Cop<'a> for TrailingCommaInBlockArgs {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let count = node.args_node().map_or(0, |args| {
            args.descendants_of(&[Kind::Arg, Kind::Optarg, Kind::Kwoptarg])
                .count()
        });
        if count < 2 || node.send_node().is_some_and(Node::is_lambda_literal) {
            return;
        }
        if let Some(comma) = last_argument_token(cx, node).filter(|token| token.is_comma()) {
            let range = comma.range(cx.src);
            let message = "Useless trailing comma present in block arguments.";
            cx.add(range, message, |fix| fix.remove(range));
        }
    }
}
