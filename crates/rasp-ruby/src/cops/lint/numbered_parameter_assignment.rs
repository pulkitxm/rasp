use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Lvasgn],
    make: |_| Box::new(NumberedParameterAssignment),
    ..CopDef::new("Lint/NumberedParameterAssignment")
};

struct NumberedParameterAssignment;

impl<'a> Cop<'a> for NumberedParameterAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(digits) = node
            .sym(0)
            .and_then(|name| name.strip_prefix('_'))
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        else {
            return;
        };
        let message = match digits.trim_start_matches('0') {
            number if number.len() == 1 => {
                format!("`_{number}` is reserved for numbered parameter; consider another name.")
            }
            number => {
                let number = if number.is_empty() { "0" } else { number };
                format!("`_{number}` is similar to numbered parameter; consider another name.")
            }
        };
        cx.offense(node, message);
    }
}
