use super::signature::is_signature;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(VoidCheckedTests),
    ..CopDef::new("Sorbet/VoidCheckedTests")
};

crate::patterns! {
    CHECKED_TESTS = r"(call _ :checked (sym :tests))";
}

const MESSAGE: &str = "Returning `.void` from a sig marked `.checked(:tests)` means that the method will return a \
     different value in non-test environments (possibly with different truthiness). Either use \
     `.returns(T.anything).checked(:tests)` to keep checking in tests, or \
     `.void.checked(:never)` to leave it untouched.";

struct VoidCheckedTests;

fn is_for_initialize(signature: Node<'_>) -> bool {
    let mut later = signature
        .right_siblings()
        .filter_map(|sibling| sibling.node());
    let definition = later.find(|sibling| sibling.is_any_def());
    definition.is_some_and(|definition| definition.is_method("initialize"))
}

fn void_call(signature: Node<'_>) -> Option<Node<'_>> {
    let mut next = signature.body();
    while let Some(call) = next.filter(|call| call.is_any(&[Kind::Send, Kind::Csend])) {
        if call.is_method("void") {
            return Some(call);
        }
        next = call.receiver();
    }
    None
}

impl<'a> Cop<'a> for VoidCheckedTests {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_signature(node) || !node.each_node().any(|call| CHECKED_TESTS.matches(call)) {
            return;
        }
        let void = void_call(node);
        let selector = void
            .filter(|_| !is_for_initialize(node))
            .and_then(Node::loc_selector);
        if let Some(selector) = selector {
            let is_bare = void.is_some_and(|void| void.loc_begin().is_none());
            cx.add(selector, MESSAGE, |fix| {
                if is_bare {
                    fix.replace(selector, "returns(T.anything)");
                }
            });
        }
    }
}
