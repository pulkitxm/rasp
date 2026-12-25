use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return],
    make: |_| Box::new(ReturnInVoidContext),
    ..CopDef::new("Lint/ReturnInVoidContext")
};

struct ReturnInVoidContext;

impl<'a> Cop<'a> for ReturnInVoidContext {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.child_nodes().next().is_none() {
            return;
        }
        let Some(method) = node
            .ancestors()
            .find(|n| n.is_any_def())
            .filter(|def| def.is_void_context())
        else {
            return;
        };
        let changes_scope = |ancestor: Node<'_>| {
            ancestor.is_any_block()
                && ancestor.is_method_in(&["lambda", "define_method", "define_singleton_method"])
        };
        if node.ancestors().any(changes_scope) {
            return;
        }
        if let Some(keyword) = node.loc_keyword() {
            let name = method.method_name();
            cx.offense(keyword, format!("Do not return a value in `{name}`."));
        }
    }
}
