use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Optarg, Kind::Kwoptarg],
    make: |_| Box::new(CircularArgumentReference),
    ..CopDef::new("Lint/CircularArgumentReference")
};

struct CircularArgumentReference;

fn circular_reference<'a>(name: &str, value: Node<'a>) -> Option<Node<'a>> {
    let mut seen = vec![name];
    let mut current = value;
    while current.is(Kind::Lvasgn) {
        seen.extend(current.sym(0));
        current = current.node(1)?;
    }
    (current.is(Kind::Lvar) && seen.contains(&current.sym(0)?)).then_some(current)
}

impl<'a> Cop<'a> for CircularArgumentReference {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(name), Some(value)) = (node.sym(0), node.node(1)) else {
            return;
        };
        if let Some(reference) = circular_reference(name, value) {
            cx.offense(
                reference,
                format!("Circular argument reference - `{name}`."),
            );
        }
    }
}
