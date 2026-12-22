use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["eval"],
    make: |_| Box::new(Eval),
    ..CopDef::new("Security/Eval")
};

struct Eval;

fn is_kernel_or_binding(receiver: Node<'_>) -> bool {
    receiver.is_global_const("Kernel")
        || (receiver.is(Kind::Send)
            && receiver.child_count() == 2
            && receiver.is_command("binding"))
}

impl<'a> Cop<'a> for Eval {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(code) = node.first_argument() else {
            return;
        };
        if node.receiver().is_none_or(is_kernel_or_binding)
            && !code.is(Kind::Str)
            && !(code.is(Kind::Dstr) && code.is_recursive_literal())
            && let Some(selector) = node.loc_selector()
        {
            cx.offense(selector, "The use of `eval` is a serious security risk.");
        }
    }
}
