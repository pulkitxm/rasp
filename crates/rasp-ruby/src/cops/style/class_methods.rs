use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(ClassMethods),
    ..CopDef::new("Style/ClassMethods")
};

struct ClassMethods;

fn check<'a>(cx: &Cx<'a>, class: Node<'a>, node: Node<'a>) {
    let Some(receiver) = node.receiver().filter(|receiver| *receiver == class) else {
        return;
    };
    let Some(name) = receiver.loc_name() else {
        return;
    };
    let method = node.method_name();
    let message = format!(
        "Use `self.{method}` instead of `{}.{method}`.",
        class.source()
    );
    cx.add(name, message, |fix| fix.replace(receiver, "self"));
}

impl<'a> Cop<'a> for ClassMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(class), Some(body)) = (node.node(0), node.body()) else {
            return;
        };
        if body.is(Kind::Defs) {
            check(cx, class, body);
        } else if body.is(Kind::Begin) {
            for def in body.child_nodes().filter(|n| n.is(Kind::Defs)) {
                check(cx, class, def);
            }
        }
    }
}
