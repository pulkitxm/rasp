use super::exploration::{is_assertion, is_lifecycle_hook, is_test_class, methods};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| Box::new(AssertionInLifecycleHook),
    ..CopDef::new("Minitest/AssertionInLifecycleHook")
};

struct AssertionInLifecycleHook;

impl<'a> Cop<'a> for AssertionInLifecycleHook {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_test_class(node) {
            return;
        }
        let hooks = methods(node).into_iter();
        for hook in hooks.filter(|method| is_lifecycle_hook(*method)) {
            let calls = hook.descendants_of(&[Kind::Send]);
            for call in calls.filter(|call| is_assertion(*call)) {
                let (assertion, hook) = (call.method_name(), hook.method_name());
                cx.offense(call, format!("Do not use `{assertion}` in `{hook}` hook."));
            }
        }
    }
}
