use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["load", "restore"],
    make: |_| Box::new(MarshalLoad),
    ..CopDef::new("Security/MarshalLoad")
};

struct MarshalLoad;

fn is_on_marshal(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node
            .receiver()
            .is_some_and(|r| r.is_global_const("Marshal"))
}

impl<'a> Cop<'a> for MarshalLoad {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let ([source] | [source, _]) = *node.arguments() else {
            return;
        };
        let is_dump = is_on_marshal(source) && source.is_method("dump");
        if is_on_marshal(node)
            && !is_dump
            && let Some(selector) = node.loc_selector()
        {
            cx.offense(
                selector,
                format!("Avoid using `Marshal.{}`.", node.method_name()),
            );
        }
    }
}
