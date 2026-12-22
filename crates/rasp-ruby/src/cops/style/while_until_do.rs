use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::While, Kind::Until],
    autocorrect: true,
    make: |_| Box::new(WhileUntilDo),
    ..CopDef::new("Style/WhileUntilDo")
};

struct WhileUntilDo;

impl<'a> Cop<'a> for WhileUntilDo {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(condition)) =
            (node.loc_begin().filter(|_| node.is_do()), node.condition())
        else {
            return;
        };
        let is_body_on_same_line = node
            .body()
            .is_some_and(|body| body.first_line() == begin.line());
        if node.is_single_line() || is_body_on_same_line {
            return;
        }
        let message = format!("Do not use `do` with multi-line `{}`.", node.keyword());
        cx.add(begin, message, |fix| {
            fix.remove(condition.range().end().join(begin));
        });
    }
}
