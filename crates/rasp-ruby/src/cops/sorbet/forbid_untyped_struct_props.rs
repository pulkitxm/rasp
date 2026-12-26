use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(ForbidUntypedStructProps::default()),
    ..CopDef::new("Sorbet/ForbidUntypedStructProps")
};

crate::patterns! {
    STRUCT = r"(class (const ...) (const (const nil? :T) {:Struct :ImmutableStruct}) ...)";
    PROPERTY = r"(send nil? {:prop :const} _ $_ ...)";
    UNTYPED = r"(send (const nil? :T) :untyped)";
    NILABLE = r"(send (const nil? :T) :nilable $_)";
}

#[derive(Default)]
struct ForbidUntypedStructProps {
    checked_end: usize,
}

fn is_untyped(kind: Node<'_>) -> bool {
    let mut inner = kind;
    while let Some(found) = NILABLE.captures(inner) {
        match found[0].node() {
            Some(node) => inner = node,
            None => return false,
        }
    }
    UNTYPED.matches(inner)
}

impl<'a> Cop<'a> for ForbidUntypedStructProps {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.end_pos() <= self.checked_end || !STRUCT.matches(node) {
            return;
        }
        self.checked_end = node.end_pos();
        for call in node.descendants_of(&[Kind::Send]) {
            let property = PROPERTY.captures(call);
            let kind = property.and_then(|found| found[0].node());
            if let Some(kind) = kind.filter(|kind| is_untyped(*kind)) {
                cx.offense(kind, "Struct props cannot be T.untyped");
            }
        }
    }
}
