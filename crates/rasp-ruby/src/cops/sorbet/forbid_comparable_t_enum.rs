use super::enumeration::surrounding_enumeration;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include", "prepend"],
    make: |_| Box::new(ForbidComparableTEnum),
    ..CopDef::new("Sorbet/ForbidComparableTEnum")
};

crate::patterns! {
    COMPARABLE = r"(send nil? {:include :prepend} (const nil? :Comparable))";
}

const MESSAGE: &str =
    "Do not use `T::Enum` as a comparable object because of significant performance overhead.";

struct ForbidComparableTEnum;

impl<'a> Cop<'a> for ForbidComparableTEnum {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if COMPARABLE.matches(node) && surrounding_enumeration(node).is_some() {
            cx.offense(node, MESSAGE);
        }
    }
}
