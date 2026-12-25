use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["monotonic_time"],
    autocorrect: true,
    make: |_| Box::new(ConcurrentMonotonicTime),
    ..CopDef::new("Performance/ConcurrentMonotonicTime")
};

crate::patterns! {
    TIME = r"(send (const {nil? cbase} :Concurrent) :monotonic_time ...)";
}

struct ConcurrentMonotonicTime;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !TIME.matches(node) {
        return None;
    }
    let unit = node.first_argument();
    let unit = unit.map_or_default(|unit| format!(", {}", unit.source()));
    let better = format!("Process.clock_gettime(Process::CLOCK_MONOTONIC{unit})");
    cx.add(
        node,
        format!("Use `{better}` instead of `{}`.", node.source()),
        |fix| fix.replace(node, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for ConcurrentMonotonicTime {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
