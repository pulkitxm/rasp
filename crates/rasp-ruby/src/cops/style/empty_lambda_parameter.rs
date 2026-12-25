use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_parameter::check_empty_parameter;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLambdaParameter),
    ..CopDef::new("Style/EmptyLambdaParameter")
};

struct EmptyLambdaParameter;

const MSG: &str = "Omit parentheses for the empty lambda parameters.";

impl<'a> Cop<'a> for EmptyLambdaParameter {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(send) = node.send_node()
            && send.is(Kind::Send)
            && send.is_lambda_literal()
        {
            check_empty_parameter(cx, node, MSG, |fix, args| {
                fix.remove(send.range().end().with_end(args.end_pos()));
            });
        }
    }
}
