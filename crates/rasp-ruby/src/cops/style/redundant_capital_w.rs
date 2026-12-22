use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_literal::percent_type;
use crate::kind::Kind;
use crate::util::is_double_quotes_required;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(RedundantCapitalW),
    ..CopDef::new("Style/RedundantCapitalW")
};

struct RedundantCapitalW;

fn is_interpolation_required(node: Node<'_>) -> bool {
    node.child_nodes()
        .any(|word| word.is(Kind::Dstr) || is_double_quotes_required(word.source()))
}

impl<'a> Cop<'a> for RedundantCapitalW {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if percent_type(node) != Some("%W") || is_interpolation_required(node) {
            return;
        }
        let message = "Do not use `%W` unless interpolation is needed. If not, use `%w`.";
        cx.add(node, message, |fix| {
            if let Some(begin) = node.loc_begin() {
                fix.replace(begin, begin.source().replace('W', "w"));
            }
        });
    }
}
