use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["fetch"],
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(HashFetchChain),
    ..CopDef::new("Style/HashFetchChain")
};

struct HashFetchChain;

fn is_empty_default(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Nil => true,
        Kind::Hash => node.child_count() == 0,
        Kind::Send => {
            node.child_count() == 2
                && node.is_method("new")
                && node
                    .receiver()
                    .is_some_and(|receiver| receiver.is_global_const("Hash"))
        }
        _ => false,
    }
}

fn is_diggable(node: Node<'_>) -> bool {
    node.is_call()
        && node.is_method("fetch")
        && node.child_count() == 4
        && node.last_argument().is_some_and(is_empty_default)
}

impl<'a> Cop<'a> for HashFetchChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.is_ignored_node(node)
            || !node
                .last_argument()
                .is_some_and(|default| default.is(Kind::Nil))
        {
            return;
        }
        let mut arguments = Vec::new();
        let mut current = Some(node);
        let mut selector = None;
        while let Some(fetch) = current.filter(|fetch| is_diggable(*fetch)) {
            arguments.extend(fetch.first_argument().map(Node::source));
            cx.ignore_node(fetch);
            selector = fetch.loc_selector();
            current = fetch.receiver();
        }
        let Some(selector) = selector.filter(|_| arguments.len() > 1) else {
            return;
        };
        arguments.reverse();
        let replacement = format!("dig({})", arguments.join(", "));
        let range = selector.join(node.range().end());
        cx.add(range, format!("Use `{replacement}` instead."), |fix| {
            fix.replace(range, &replacement);
        });
    }
}
