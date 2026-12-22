use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock],
    min_ruby: 27,
    make: |_| Box::new(NumberedParametersLimit),
    ..CopDef::new("Style/NumberedParametersLimit")
};

struct NumberedParametersLimit;

fn is_numbered_parameter(name: &str) -> bool {
    matches!(name.as_bytes(), [b'_', b'1'..=b'9'])
}

impl<'a> Cop<'a> for NumberedParametersLimit {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let count = node
            .descendants_of(&[Kind::Lvar])
            .map(Node::source)
            .filter(|name| is_numbered_parameter(name))
            .collect::<HashSet<_>>()
            .len();
        let max = cx.config.int("Max").unwrap_or(1).min(9);
        if i64::try_from(count).is_ok_and(|count| count <= max) {
            return;
        }
        let parameter = if max > 1 { "parameters" } else { "parameter" };
        cx.offense(
            node,
            format!("Avoid using more than {max} numbered {parameter}; {count} detected."),
        );
    }
}
