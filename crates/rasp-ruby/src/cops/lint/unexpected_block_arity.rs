use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    make: |_| Box::new(UnexpectedBlockArity),
    ..CopDef::new("Lint/UnexpectedBlockArity")
};

struct UnexpectedBlockArity;

fn arity(block: Node<'_>) -> Option<i64> {
    let arguments = block.arguments();
    match block.kind() {
        Kind::Numblock => block
            .child(1)
            .int()
            .and_then(|count| i64::try_from(count).ok()),
        Kind::Itblock => Some(1),
        _ if arguments.iter().any(|arg| arg.is(Kind::Restarg)) => None,
        _ => {
            let is_positional =
                |arg: &&Node<'_>| arg.is_any(&[Kind::Arg, Kind::Optarg, Kind::Mlhs]);
            i64::try_from(arguments.iter().filter(is_positional).count()).ok()
        }
    }
}

impl<'a> Cop<'a> for UnexpectedBlockArity {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let method = node.method_name();
        let Some(expected) = cx
            .config
            .map("Methods")
            .and_then(|methods| methods.get(method))
            .and_then(|expected| expected.as_int())
            .filter(|_| node.receiver().is_some())
        else {
            return;
        };
        if let Some(actual) = arity(node).filter(|actual| *actual < expected) {
            let message = format!(
                "`{method}` expects at least {expected} positional arguments, got {actual}."
            );
            cx.offense(node, message);
        }
    }
}
