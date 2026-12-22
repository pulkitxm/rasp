use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_receivers::is_allowed_receiver;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["fetch", "new"],
    autocorrect: true,
    make: |_| Box::new(UselessDefaultValueArgument),
    ..CopDef::new("Lint/UselessDefaultValueArgument")
};

struct UselessDefaultValueArgument;

fn superseded_default<'a>(block: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
    let send = block.send_node().filter(|send| send.child_count() == 4)?;
    let receiver = send.receiver()?;
    let takes_default = (send.is_call() && send.is_method("fetch"))
        || (send.is(Kind::Send) && send.is_method("new") && receiver.is_global_const("Array"));
    takes_default.then_some((send.node(2)?, send.node(3)?))
}

impl<'a> Cop<'a> for UselessDefaultValueArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver() else {
            return;
        };
        let Some((previous, default)) = node.parent().and_then(superseded_default) else {
            return;
        };
        if is_allowed_receiver(cx, receiver) || (default.is(Kind::Hash) && !default.is_braces()) {
            return;
        }
        cx.add(default, "Block supersedes default value argument.", |fix| {
            fix.remove(previous.range().end().join(default.range()));
        });
    }
}
