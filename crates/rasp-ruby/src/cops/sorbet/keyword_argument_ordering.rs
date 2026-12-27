use super::signature::is_signature;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(KeywordArgumentOrdering),
    ..CopDef::new("Sorbet/KeywordArgumentOrdering")
};

const LAST: &[Kind] = &[Kind::Kwoptarg, Kind::Blockarg, Kind::Kwrestarg];

struct KeywordArgumentOrdering;

impl<'a> Cop<'a> for KeywordArgumentOrdering {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let next = node.right_sibling().node().filter(|_| is_signature(node));
        let Some(method) = next else {
            return;
        };
        let parameters = method.arguments();
        let behind_last = parameters
            .iter()
            .rposition(|parameter| !parameter.is_any(LAST));
        for parameter in &parameters[..behind_last.unwrap_or(0)] {
            if parameter.is(Kind::Kwoptarg) {
                let message =
                    "Optional keyword arguments must be at the end of the parameter list.";
                cx.offense(*parameter, message);
            }
        }
    }
}
