use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Return, Kind::Array],
    autocorrect: true,
    make: |_| Box::new(MinMax),
    ..CopDef::new("Style/MinMax")
};

struct MinMax;

fn receiver_of<'a>(node: Node<'a>, method: &str) -> Option<Node<'a>> {
    let is_match = node.is(Kind::Send) && node.child_count() == 2 && node.is_method(method);
    node.receiver().filter(|_| is_match)
}

impl<'a> Cop<'a> for MinMax {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(min), Some(max)) = (node.node(0), node.node(1)) else {
            return;
        };
        let Some(receiver) = receiver_of(min, "min").filter(|&receiver| {
            node.child_count() == 2 && receiver_of(max, "max") == Some(receiver)
        }) else {
            return;
        };
        let range = if node.is(Kind::Return) {
            min.range().join(max.range())
        } else {
            node.range()
        };
        let prefer = format!("{}.minmax", receiver.source());
        let message = format!("Use `{prefer}` instead of `{}`.", range.source());
        cx.add(range, message, |fix| fix.replace(range, &prefer));
    }
}
