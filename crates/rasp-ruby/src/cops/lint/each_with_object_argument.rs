use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["each_with_object"],
    make: |_| Box::new(EachWithObjectArgument),
    ..CopDef::new("Lint/EachWithObjectArgument")
};

struct EachWithObjectArgument;

impl<'a> Cop<'a> for EachWithObjectArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let &[argument] = node.arguments().as_slice()
            && argument.kind().is_immutable_literal()
        {
            cx.offense(
                node,
                "The argument to each_with_object cannot be immutable.",
            );
        }
    }
}
