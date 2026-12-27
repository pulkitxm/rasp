use super::enumeration::{is_enumeration, surrounding_enumeration};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class, Kind::Block],
    make: |_| Box::new(MultipleTEnumValues),
    ..CopDef::new("Sorbet/MultipleTEnumValues")
};

struct MultipleTEnumValues;

fn count_values(block: Node<'_>) -> usize {
    let Some(body) = block.body() else {
        return 0;
    };
    let is_value = |node: &Node<'_>| node.is(Kind::Casgn);
    if body.is(Kind::Begin) {
        body.child_nodes().filter(is_value).count()
    } else {
        usize::from(is_value(&body))
    }
}

fn incomplete_enumeration(node: Node<'_>) -> Option<Node<'_>> {
    if node.is(Kind::Class) {
        return (is_enumeration(node) && node.body().is_none()).then_some(node);
    }
    let is_values = node
        .send_node()
        .is_some_and(|call| call.is_command("enums"));
    let enumeration = surrounding_enumeration(node).filter(|_| is_values)?;
    (count_values(node) < 2).then_some(enumeration)
}

impl<'a> Cop<'a> for MultipleTEnumValues {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(enumeration) = incomplete_enumeration(node) {
            cx.offense(enumeration, "`T::Enum` should have at least two values.");
        }
    }
}
