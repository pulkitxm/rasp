use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["lambda"],
    autocorrect: true,
    make: |_| Box::new(StabbyLambdaParentheses),
    ..CopDef::new("Style/StabbyLambdaParentheses")
};

struct StabbyLambdaParentheses;

fn is_parentheses_required(args: Node<'_>) -> bool {
    args.node(0).is_some_and(|first| first.is(Kind::Mlhs))
        || args.child_nodes().any(|child| child.is(Kind::Shadowarg))
        || args
            .descendants()
            .any(|child| child.is_any_block() || (child.is(Kind::Hash) && child.is_braces()))
}

fn check_redundant<'a>(cx: &Cx<'a>, args: Node<'a>) {
    let (Some(open), Some(close), Some(first), Some(last)) = (
        args.loc_begin(),
        args.loc_end(),
        args.node(0),
        args.last_child().node(),
    ) else {
        return;
    };
    let leading = open.end().with_end(first.begin_pos());
    let trailing = last.range().end().with_end(close.begin_pos());
    if is_parentheses_required(args)
        || !leading.source().strip_ws().is_empty()
        || !trailing.source().strip_ws().is_empty()
    {
        return;
    }
    let message = "Do not wrap stabby lambda arguments with parentheses.";
    cx.add(args, message, |fix| {
        fix.remove(open.join(leading));
        fix.remove(trailing.join(close));
    });
}

impl<'a> Cop<'a> for StabbyLambdaParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let args = node
            .block_node()
            .filter(|block| node.is_lambda_literal() && block.has_arguments())
            .and_then(Node::args_node);
        let Some(args) = args else {
            return;
        };
        match cx.style() {
            "require_parentheses" if args.loc_begin().is_none() => {
                let message = "Wrap stabby lambda arguments with parentheses.";
                cx.add(args, message, |fix| fix.wrap(args, "(", ")"));
            }
            "require_no_parentheses" => check_redundant(cx, args),
            _ => {}
        }
    }
}
