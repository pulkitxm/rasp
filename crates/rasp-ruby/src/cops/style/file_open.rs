use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    make: |_| Box::new(FileOpen),
    ..CopDef::new("Style/FileOpen")
};

struct FileOpen;

fn is_leaking(node: Node<'_>) -> bool {
    if !node.is_value_used() {
        return true;
    }
    node.parent().is_some_and(|parent| {
        parent.is(Kind::Lvasgn) || parent.receiver().is_some_and(|receiver| receiver == node)
    })
}

impl<'a> Cop<'a> for FileOpen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("File"))
            && !node.has_block_argument()
            && is_leaking(node)
        {
            cx.offense(
                node,
                "`File.open` without a block may leak a file descriptor; use the block form.",
            );
        }
    }
}
