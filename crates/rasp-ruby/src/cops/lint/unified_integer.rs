use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Const],
    autocorrect: true,
    make: |_| Box::new(UnifiedInteger),
    ..CopDef::new("Lint/UnifiedInteger")
};

struct UnifiedInteger;

impl<'a> Cop<'a> for UnifiedInteger {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let class = node.short_name();
        if !node.is_global_const("Fixnum") && !node.is_global_const("Bignum") {
            return;
        }
        cx.add(
            node,
            format!("Use `Integer` instead of `{class}`."),
            |fix| {
                if cx.ruby > 23
                    && let Some(name) = node.loc_name()
                {
                    fix.replace(name, "Integer");
                }
            },
        );
    }
}
