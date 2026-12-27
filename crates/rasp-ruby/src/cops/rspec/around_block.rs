use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    make: |_| Box::new(AroundBlock),
    ..CopDef::new("RSpec/AroundBlock")
};

struct AroundBlock;

fn is_around_hook(call: Node<'_>) -> bool {
    is_own(call, &["around"])
        && match call.arguments()[..] {
            [] => true,
            [scope] => scope.is(Kind::Sym),
            _ => false,
        }
}

fn is_variable(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Lvar) && node.sym(0) == Some(name)
}

fn passes_on(node: Node<'_>, name: &str) -> bool {
    let is_run = |receiver| {
        is_variable(receiver, name) && node.is_method_in(&["call", "run"]) && !node.has_arguments()
    };
    match node.kind() {
        Kind::Send => {
            node.receiver().is_some_and(is_run)
                || node
                    .arguments()
                    .iter()
                    .any(|argument| is_variable(*argument, name))
        }
        Kind::Yield | Kind::BlockPass => node.child_nodes().any(|child| is_variable(child, name)),
        _ => false,
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    node.send_node().filter(|call| is_around_hook(*call))?;
    let (name, place) = match node.kind() {
        Kind::Numblock => ("_1", node.body()?),
        Kind::Itblock => ("it", node.body()?),
        _ => {
            let Some(proxy) = node.args_node().and_then(|arguments| arguments.node(0)) else {
                cx.offense(node, "Test object should be passed to around block.");
                return None;
            };
            (proxy.sym(0)?, proxy)
        }
    };
    if !node.each_node().any(|inner| passes_on(inner, name)) {
        let message = format!("You should call `{name}.call` or `{name}.run`.");
        cx.offense(place, message);
    }
    Some(())
}

impl<'a> Cop<'a> for AroundBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
