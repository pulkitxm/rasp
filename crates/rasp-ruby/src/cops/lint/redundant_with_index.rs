use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RedundantWithIndex),
    ..CopDef::new("Lint/RedundantWithIndex")
};

struct RedundantWithIndex;

fn ignores_index(block: Node<'_>) -> bool {
    match block.kind() {
        Kind::Block => match block.arguments()[..] {
            [] => true,
            [argument] => argument.is(Kind::Arg),
            _ => false,
        },
        Kind::Numblock => block.child(1).int() == Some(1),
        _ => true,
    }
}

impl<'a> Cop<'a> for RedundantWithIndex {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node.send_node().filter(|send| send.is_call()) else {
            return;
        };
        let (Some(receiver), Some(selector)) = (send.receiver(), send.loc_selector()) else {
            return;
        };
        let is_each = send.is_method("each_with_index");
        if !(is_each || (send.is_method("with_index") && receiver.receiver().is_some()))
            || !ignores_index(node)
        {
            return;
        }
        let range = selector.with_end(send.end_pos());
        let message = if is_each {
            "Use `each` instead of `each_with_index`."
        } else {
            "Remove redundant `with_index`."
        };
        cx.add(range, message, |fix| {
            if is_each {
                fix.replace(selector, "each");
            } else {
                fix.remove(range);
                if let Some(dot) = send.loc_dot() {
                    fix.remove(dot);
                }
            }
        });
    }
}
