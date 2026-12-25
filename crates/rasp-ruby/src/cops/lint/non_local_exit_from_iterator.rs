use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return],
    make: |_| Box::new(NonLocalExitFromIterator),
    ..CopDef::new("Lint/NonLocalExitFromIterator")
};

struct NonLocalExitFromIterator;

const MSG: &str = "Non-local exit from iterator, without return value. \
                   `next`, `break`, `Array#find`, `Array#any?`, etc. is preferred.";

fn is_define_method(send: Node<'_>) -> bool {
    send.is(Kind::Send)
        && send.child_count() == 3
        && send.is_method_in(&["define_method", "define_singleton_method"])
}

impl<'a> Cop<'a> for NonLocalExitFromIterator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.child_count() > 0 {
            return;
        }
        for scope in node.ancestors() {
            if scope.is_any_def() {
                return;
            }
            let Some(send) = scope.send_node() else {
                continue;
            };
            if send.is_method("lambda") || is_define_method(send) {
                return;
            }
            let has_arguments = !scope.is(Kind::Block) || !scope.argument_list().is_empty();
            if has_arguments && send.is_call() && send.receiver().is_some() {
                if let Some(keyword) = node.loc_keyword() {
                    cx.offense(keyword, MSG);
                }
                return;
            }
        }
    }
}
