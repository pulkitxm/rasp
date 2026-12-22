use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RedundantWithObject),
    ..CopDef::new("Lint/RedundantWithObject")
};

struct RedundantWithObject;

fn ignores_object(block: Node<'_>) -> bool {
    match block.kind() {
        Kind::Block => {
            matches!(block.arguments()[..], [argument] if argument.is(Kind::Arg))
        }
        Kind::Numblock => block.child(1).int() == Some(1),
        _ => true,
    }
}

impl<'a> Cop<'a> for RedundantWithObject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node
            .send_node()
            .filter(|send| send.is_call() && send.child_count() == 3)
        else {
            return;
        };
        let is_each = send.is_method("each_with_object");
        if (!is_each && !send.is_method("with_object")) || !ignores_object(node) {
            return;
        }
        let Some(selector) = send.loc_selector() else {
            return;
        };
        let range = selector.with_end(send.end_pos());
        let message = if is_each {
            "Use `each` instead of `each_with_object`."
        } else {
            "Remove redundant `with_object`."
        };
        cx.add(range, message, |fix| {
            if is_each {
                fix.replace(range, "each");
                return;
            }
            fix.remove(range);
            match send.loc_dot() {
                Some(dot) => fix.remove(dot),
                None => cx.abort(),
            }
        });
    }
}
