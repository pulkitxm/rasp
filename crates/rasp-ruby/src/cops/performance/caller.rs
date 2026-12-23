use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["first", "[]"],
    autocorrect: true,
    make: |_| Box::new(Caller),
    ..CopDef::new("Performance/Caller")
};

crate::patterns! {
    SLOW = r"{(send (send nil? {:caller :caller_locations} (int _)?) :first) (send (send nil? {:caller :caller_locations} (int _)?) :[] int)}";
}

struct Caller;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !SLOW.matches(node) {
        return None;
    }
    let caller = node.receiver()?;
    let value = |number: Option<Node<'_>>| number.and_then(|number| number.child(0).int());
    let mut level = value(caller.first_argument()).unwrap_or(1);
    if node.is_method("[]") {
        level += value(node.first_argument())?;
    }
    let better = format!("{}({level}..{level}).first", caller.method_name());
    cx.add(
        node,
        format!("Use `{better}` instead of `{}`.", node.source()),
        |fix| fix.replace(node, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for Caller {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
