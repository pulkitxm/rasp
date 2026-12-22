use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_parameter::check_empty_parameter;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyBlockParameter),
    ..CopDef::new("Style/EmptyBlockParameter")
};

struct EmptyBlockParameter;

const MSG: &str = "Omit pipes for the empty block parameters.";

impl<'a> Cop<'a> for EmptyBlockParameter {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(send), Some(begin)) = (node.send_node(), node.loc_begin()) else {
            return;
        };
        if !(send.is(Kind::Send) && send.is_lambda_literal()) {
            check_empty_parameter(cx, node, MSG, |fix, args| {
                fix.remove(begin.end().with_end(args.end_pos()));
            });
        }
    }
}
