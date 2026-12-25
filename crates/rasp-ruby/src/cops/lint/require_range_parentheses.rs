use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Erange, Kind::Irange],
    make: |_| Box::new(RequireRangeParentheses),
    ..CopDef::new("Lint/RequireRangeParentheses")
};

struct RequireRangeParentheses;

impl<'a> Cop<'a> for RequireRangeParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(first), Some(last), Some(operator)) =
            (node.node(0), node.node(1), node.loc_operator())
        else {
            return;
        };
        if operator.line() == last.first_line()
            || node.parent().is_some_and(|parent| parent.is(Kind::Begin))
        {
            return;
        }
        let message = format!(
            "Wrap the range literal `{}{}` in parentheses to avoid confusion with an endless \
             range.",
            first.source(),
            operator.source()
        );
        cx.offense(node, message);
    }
}
