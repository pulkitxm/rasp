use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["raise", "fail"],
    autocorrect: true,
    make: |_| Box::new(RaiseException),
    ..CopDef::new("Lint/RaiseException")
};

struct RaiseException;

fn exception_class(node: Node<'_>) -> Option<Node<'_>> {
    let argument = node.node(2).filter(|_| node.receiver().is_none())?;
    let class = if argument.is(Kind::Send) {
        argument
            .receiver()
            .filter(|_| argument.is_method("new") && node.child_count() == 3)?
    } else {
        argument
    };
    class.is_global_const("Exception").then_some(class)
}

fn is_in_allowed_namespace(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let allowed = cx.config.strings("AllowedImplicitNamespaces");
    node.ancestors()
        .filter(|ancestor| ancestor.is(Kind::Module))
        .filter_map(|module| module.node(0))
        .any(|name| allowed.iter().any(|namespace| namespace == name.source()))
}

impl<'a> Cop<'a> for RaiseException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(class) = exception_class(node) else {
            return;
        };
        let is_absolute = class.namespace().is_some();
        if !is_absolute && is_in_allowed_namespace(cx, node) {
            return;
        }
        let prefer = if is_absolute {
            "::StandardError"
        } else {
            "StandardError"
        };
        cx.add(class, "Use `StandardError` over `Exception`.", |fix| {
            fix.replace(class, prefer);
        });
    }
}
