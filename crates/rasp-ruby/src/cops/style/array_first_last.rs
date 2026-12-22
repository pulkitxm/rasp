use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]"],
    autocorrect: true,
    make: |_| Box::new(ArrayFirstLast),
    ..CopDef::new("Style/ArrayFirstLast")
};

struct ArrayFirstLast;

fn innermost_braces_node(node: Node<'_>) -> Option<Node<'_>> {
    let receiver = node.receiver()?;
    if receiver.is(Kind::Send) && receiver.is_method("[]") {
        innermost_braces_node(receiver)
    } else {
        Some(node)
    }
}

fn is_excluded(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| match parent.kind() {
        Kind::Send => parent.is_method_in(&["[]", "[]="]),
        Kind::OpAsgn | Kind::OrAsgn | Kind::AndAsgn => parent.node(0) == Some(node),
        _ => false,
    })
}

impl<'a> Cop<'a> for ArrayFirstLast {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let index = node
            .first_argument()
            .filter(|arg| node.child_count() == 3 && arg.is(Kind::Int))
            .and_then(|arg| arg.child(0).int());
        let preferred = match index {
            Some(0) => "first",
            Some(-1) => "last",
            _ => return,
        };
        let Some(node) = innermost_braces_node(node).filter(|node| !is_excluded(*node)) else {
            return;
        };
        let Some(selector) = node.loc_selector() else {
            return;
        };
        let (range, dot) = if node.loc_dot().is_some() {
            (selector.with_end(node.end_pos()), "")
        } else {
            (selector, ".")
        };
        cx.add(range, format!("Use `{preferred}`."), |fix| {
            fix.replace(range, format!("{dot}{preferred}"));
        });
    }
}
