use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(Proc),
    ..CopDef::new("Style/Proc")
};

struct Proc;

impl<'a> Cop<'a> for Proc {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node.send_node().filter(|send| {
            send.is(Kind::Send)
                && send.child_count() == 2
                && send.is_method("new")
                && send.receiver().is_some_and(|r| r.is_global_const("Proc"))
        }) else {
            return;
        };
        cx.add(send, "Use `proc` instead of `Proc.new`.", |fix| {
            fix.replace(send, "proc");
        });
    }
}
