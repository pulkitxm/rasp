use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sym],
    autocorrect: true,
    make: |_| Box::new(BooleanSymbol),
    ..CopDef::new("Lint/BooleanSymbol")
};

struct BooleanSymbol;

impl<'a> Cop<'a> for BooleanSymbol {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(name @ ("true" | "false")) = node.sym(0) else {
            return;
        };
        let parent = node.parent();
        if parent.is_some_and(|p| p.is(Kind::Array) && p.is_percent_literal_of("iI")) {
            return;
        }
        let message = format!("Symbol with a boolean name - you probably meant to use `{name}`.");
        cx.add(node, message, |fix| {
            let operator = parent
                .filter(|p| p.is_colon() && node.sibling_index() == Some(0))
                .and_then(Node::loc_operator);
            if let Some(operator) = operator {
                fix.remove(operator);
                fix.replace(node, format!("{} =>", node.source()));
            } else {
                fix.replace(node, node.source().replace(':', ""));
            }
        });
    }
}
