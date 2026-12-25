use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]", "slice"],
    min_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(ArraySemiInfiniteRangeSlice),
    ..CopDef::new("Performance/ArraySemiInfiniteRangeSlice")
};

struct ArraySemiInfiniteRangeSlice;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let [range] = node.arguments()[..] else {
        return None;
    };
    let receiver = node.receiver().filter(|receiver| !receiver.is_any_str())?;
    if !range.kind().is_range() {
        return None;
    }
    let count = |bound: Node<'_>| bound.child(0).int().filter(|count| *count > 0);
    let (prefer, call) = match (range.node(0), range.node(1)) {
        (Some(first), None) => ("drop", format!("drop({})", count(first)?)),
        (None, Some(last)) => {
            let extra = i128::from(range.is(Kind::Irange));
            ("take", format!("take({})", count(last)? + extra))
        }
        _ => return None,
    };
    let current = node.method_name();
    cx.add(
        node,
        format!("Use `{prefer}` instead of `{current}` with semi-infinite range."),
        |fix| fix.replace(node, format!("{}.{call}", receiver.source())),
    );
    Some(())
}

impl<'a> Cop<'a> for ArraySemiInfiniteRangeSlice {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
