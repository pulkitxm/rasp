use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    make: |_| Box::new(SharedMutableDefault),
    ..CopDef::new("Lint/SharedMutableDefault")
};

struct SharedMutableDefault;

const MSG: &str = "Do not create a Hash with a mutable default value as the default value can \
                   accidentally be changed.";

fn is_mutable(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Array, Kind::Hash])
        || (node.is(Kind::Send)
            && node.child_count() == 2
            && node.is_method("new")
            && node
                .receiver()
                .is_some_and(|r| r.is_global_const("Array") || r.is_global_const("Hash")))
}

fn is_capacity(node: Node<'_>) -> bool {
    node.is(Kind::Hash)
        && node.child_count() == 1
        && node.node(0).is_some_and(|pair| {
            pair.is(Kind::Pair)
                && pair
                    .key()
                    .is_some_and(|key| key.is(Kind::Sym) && key.sym(0) == Some("capacity"))
        })
}

impl<'a> Cop<'a> for SharedMutableDefault {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(|r| r.is_global_const("Hash")) {
            return;
        }
        let is_shared = match *node.arguments() {
            [default] => is_mutable(default) && !is_capacity(default),
            [default, options] => is_mutable(default) && is_capacity(options),
            _ => false,
        };
        if is_shared {
            cx.offense(node, MSG);
        }
    }
}
