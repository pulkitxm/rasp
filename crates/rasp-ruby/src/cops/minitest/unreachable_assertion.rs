use super::exploration::is_assertion;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(UnreachableAssertion),
    ..CopDef::new("Minitest/UnreachableAssertion")
};

struct UnreachableAssertion;

impl<'a> Cop<'a> for UnreachableAssertion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let body = node.body().filter(|body| body.is(Kind::Begin));
        let last = body.and_then(|body| body.last_child().node());
        if let Some(last) = last.filter(|last| last.is(Kind::Send) && is_assertion(*last))
            && node.is_method("assert_raises")
        {
            cx.offense(
                last,
                format!("Unreachable `{}` detected.", last.method_name()),
            );
        }
    }
}
