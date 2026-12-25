use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    make: |_| Box::new(AutoResourceCleanup),
    ..CopDef::new("Style/AutoResourceCleanup")
};

struct AutoResourceCleanup;

impl<'a> Cop<'a> for AutoResourceCleanup {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let receiver = node
            .receiver()
            .filter(|r| r.is_global_const("File") || r.is_global_const("Tempfile"));
        let (Some(receiver), Some(selector)) = (receiver, node.selector()) else {
            return;
        };
        if node.has_block_argument() || node.parent().is_some_and(|p| !p.is(Kind::Lvasgn)) {
            return;
        }
        let current = receiver.range().with_end(selector.end_pos()).source();
        cx.offense(node, format!("Use the block version of `{current}`."));
    }
}
