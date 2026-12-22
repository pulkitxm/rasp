use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["lambda"],
    autocorrect: true,
    make: |_| Box::new(SpaceInLambdaLiteral),
    ..CopDef::new("Layout/SpaceInLambdaLiteral")
};

struct SpaceInLambdaLiteral;

impl<'a> Cop<'a> for SpaceInLambdaLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(block) = node.parent().filter(|_| node.is_lambda_literal()) else {
            return;
        };
        let Some(args) = block.args_node().filter(|_| block.has_arguments()) else {
            return;
        };
        let space = node.range().end().join(args.range().begin());
        let requires_space = cx.is_style("require_space");
        if requires_space != space.is_empty() {
            return;
        }
        if requires_space {
            cx.add(
                cx.range(block.begin_pos(), args.end_pos()),
                "Use a space between `->` and `(` in lambda literals.",
                |fix| fix.insert_before(args, " "),
            );
        } else {
            cx.add(
                space,
                "Do not use spaces between `->` and `(` in lambda literals.",
                |fix| fix.remove(space),
            );
        }
    }
}
