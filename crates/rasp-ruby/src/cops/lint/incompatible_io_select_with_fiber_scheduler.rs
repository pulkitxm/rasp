use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["select"],
    autocorrect: true,
    make: |_| Box::new(IncompatibleIoSelectWithFiberScheduler),
    ..CopDef::new("Lint/IncompatibleIoSelectWithFiberScheduler")
};

struct IncompatibleIoSelectWithFiberScheduler;

fn single_io(node: Option<Node<'_>>) -> Option<Node<'_>> {
    node.filter(|array| array.is(Kind::Array) && array.child_count() == 1)?
        .node(0)
        .filter(|io| !io.is(Kind::Splat))
}

fn is_unused(node: Option<Node<'_>>) -> bool {
    node.is_none_or(|node| node.is(Kind::Nil) || (node.is(Kind::Array) && node.child_count() == 0))
}

impl<'a> Cop<'a> for IncompatibleIoSelectWithFiberScheduler {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(|r| r.is_global_const("IO")) {
            return;
        }
        let argument = |index: usize| node.node(index + 2);
        let (read, write) = (argument(0), argument(1));
        if argument(2).is_some_and(|excepts| excepts.child_count() > 0) {
            return;
        }
        let (io, method) = match (single_io(read), single_io(write)) {
            (Some(io), _) if is_unused(write) => (io, "wait_readable"),
            (_, Some(io)) if is_unused(read) => (io, "wait_writable"),
            _ => return,
        };
        let timeout = argument(3).map_or_else(String::new, |node| format!("({})", node.source()));
        let preferred = format!("{}.{method}{timeout}", io.source());
        let message = format!("Use `{preferred}` instead of `{}`.", node.source());
        cx.add(node, message, |fix| {
            if !node.parent().is_some_and(Node::is_assignment) {
                fix.replace(node, &preferred);
            }
        });
    }
}
