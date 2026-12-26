use super::short_form::ShortForm;
use super::signature::is_without_runtime;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ForbidSigWithoutRuntime::default()),
    ..CopDef::new("Sorbet/ForbidSigWithoutRuntime")
};

#[derive(Default)]
struct ForbidSigWithoutRuntime {
    short_form: ShortForm,
}

impl<'a> Cop<'a> for ForbidSigWithoutRuntime {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(call) = node.send_node().filter(|_| is_without_runtime(node)) else {
            return;
        };
        cx.add(call, "Do not use `T::Sig::WithoutRuntime.sig`.", |fix| {
            let is_defined = self.short_form.is_defined_for(cx, node);
            if let Some(selector) = call.loc_selector().filter(|_| is_defined) {
                fix.remove(cx.range(call.begin_pos(), selector.begin_pos()));
            }
        });
    }
}
