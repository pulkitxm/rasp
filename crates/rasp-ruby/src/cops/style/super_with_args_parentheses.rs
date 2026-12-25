use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Super],
    autocorrect: true,
    make: |_| Box::new(SuperWithArgsParentheses),
    ..CopDef::new("Style/SuperWithArgsParentheses")
};

struct SuperWithArgsParentheses;

impl<'a> Cop<'a> for SuperWithArgsParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(first), Some(last)) = (
            node.loc_keyword().filter(|_| !node.is_parenthesized()),
            node.first_argument(),
            node.last_argument(),
        ) else {
            return;
        };
        cx.add(node, "Use parentheses for `super` with arguments.", |fix| {
            fix.replace(keyword.end().join(first.range().begin()), "(");
            fix.insert_after(last, ")");
        });
    }
}
