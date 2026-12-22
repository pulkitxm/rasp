use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::And],
    autocorrect: true,
    make: |_| Box::new(ComparableBetween),
    ..CopDef::new("Style/ComparableBetween")
};

struct ComparableBetween;

type Operands<'a> = [Node<'a>; 2];
type Bounded<'a> = (Node<'a>, Operands<'a>);

fn operands<'a>(node: Node<'a>, value_first: &str, value_last: &str) -> Option<Bounded<'a>> {
    let pair = [node.node(0)?, node.node(2)?];
    if !node.is(Kind::Send) || node.child_count() != 3 {
        return None;
    }
    let method = node.method_name();
    if method == value_first {
        Some((pair[0], pair))
    } else {
        (method == value_last).then_some((pair[1], pair))
    }
}

fn bounds<'a>(min: Node<'a>, max: Node<'a>) -> Option<(Operands<'a>, Operands<'a>)> {
    let (min, max) = (operands(min, ">=", "<=")?, operands(max, "<=", ">=")?);
    (min.0 == max.0).then_some((min.1, max.1))
}

fn between(node: Node<'_>) -> Option<(Node<'_>, Node<'_>, Node<'_>)> {
    let (left, right) = (node.node(0)?, node.node(1)?);
    let (min, max) = bounds(left, right).or_else(|| bounds(right, left))?;
    let value = min.into_iter().find(|operand| max.contains(operand))?;
    let [min, max] = [min, max].map(|pair| pair.into_iter().find(|n| *n != value).unwrap_or(value));
    Some((value, min, max))
}

impl<'a> Cop<'a> for ComparableBetween {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((value, min, max)) = between(node) else {
            return;
        };
        let preferred = format!(
            "{}.between?({}, {})",
            value.source(),
            min.source(),
            max.source()
        );
        let message = format!("Prefer `{preferred}` over logical comparison.");
        cx.add(node, message, |fix| fix.replace(node, &preferred));
    }
}
