use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    make: |_| Box::new(OptionalArguments),
    ..CopDef::new("Style/OptionalArguments")
};

struct OptionalArguments;

impl<'a> Cop<'a> for OptionalArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let Some(last) = arguments.iter().rposition(|arg| arg.is(Kind::Arg)) else {
            return;
        };
        for argument in arguments[..last].iter().filter(|arg| arg.is(Kind::Optarg)) {
            cx.offense(
                *argument,
                "Optional arguments should appear at the end of the argument list.",
            );
        }
    }
}
