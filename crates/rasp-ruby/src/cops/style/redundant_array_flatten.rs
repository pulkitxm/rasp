use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["flatten"],
    autocorrect: true,
    make: |_| Box::new(RedundantArrayFlatten),
    ..CopDef::new("Style/RedundantArrayFlatten")
};

struct RedundantArrayFlatten;

fn is_flatten_join(join: Node<'_>) -> bool {
    let is_default_separator = match join.arguments()[..] {
        [] => true,
        [separator] => separator.is(Kind::Nil),
        _ => false,
    };
    join.is_call()
        && join.is_method("join")
        && is_default_separator
        && join.receiver().is_some_and(|flatten| {
            flatten.is_call()
                && flatten.is_method("flatten")
                && flatten.receiver().is_some()
                && flatten.child_count() <= 3
        })
}

impl<'a> Cop<'a> for RedundantArrayFlatten {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(dot) = node
            .loc_dot()
            .filter(|_| node.parent().is_some_and(is_flatten_join))
        else {
            return;
        };
        let range = dot.with_end(node.end_pos());
        cx.add(range, "Remove the redundant `flatten`.", |fix| {
            fix.remove(range);
        });
    }
}
