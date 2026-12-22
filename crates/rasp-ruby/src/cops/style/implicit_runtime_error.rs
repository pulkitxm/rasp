use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["raise", "fail"],
    make: |_| Box::new(ImplicitRuntimeError),
    ..CopDef::new("Style/ImplicitRuntimeError")
};

struct ImplicitRuntimeError;

impl<'a> Cop<'a> for ImplicitRuntimeError {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_message = node.child_count() == 3
            && node
                .first_argument()
                .is_some_and(|argument| argument.is_any(&[Kind::Str, Kind::Dstr]));
        if node.receiver().is_none() && is_message {
            let message = format!(
                "Use `{}` with an explicit exception class and message, rather than just a message.",
                node.method_name()
            );
            cx.offense(node, message);
        }
    }
}
