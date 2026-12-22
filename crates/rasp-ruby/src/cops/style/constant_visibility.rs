use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| Box::new(ConstantVisibility),
    ..CopDef::new("Style/ConstantVisibility")
};

struct ConstantVisibility;

fn is_in_class_or_module(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        Kind::Begin => is_in_class_or_module(parent),
        Kind::Class | Kind::Module => true,
        _ => false,
    })
}

fn declares_visibility(call: Node<'_>, name: &str) -> bool {
    if !call.is(Kind::Send)
        || call.receiver().is_some()
        || !call.is_method_in(&["public_constant", "private_constant"])
    {
        return false;
    }
    let mut arguments = call.arguments();
    if let Some(splat) = arguments.first().filter(|arg| arg.is(Kind::Splat)) {
        match splat.node(0) {
            Some(array) if array.is(Kind::Array) => arguments = array.child_nodes().collect(),
            _ => return true,
        }
    }
    arguments.iter().any(|argument| {
        let value = argument.child(0);
        match argument.kind() {
            Kind::Sym => value.sym() == Some(name),
            Kind::Str => value.str() == Some(name),
            _ => false,
        }
    })
}

impl<'a> Cop<'a> for ConstantVisibility {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.short_name();
        if !is_in_class_or_module(node)
            || node
                .parent()
                .is_some_and(|parent| parent.child_nodes().any(|n| declares_visibility(n, name)))
            || (cx.config.truthy("IgnoreModules")
                && node.expression().is_some_and(Node::is_class_constructor))
        {
            return;
        }
        cx.offense(
            node,
            format!(
                "Explicitly make `{name}` public or private using either `#public_constant` or `#private_constant`."
            ),
        );
    }
}
