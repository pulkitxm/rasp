use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(EmptyInterpolation),
    ..CopDef::new("Lint/EmptyInterpolation")
};

struct EmptyInterpolation;

fn is_nothing(node: Node<'_>) -> bool {
    node.is(Kind::Nil) || (node.is(Kind::Str) && node.str_value() == Some(""))
}

impl<'a> Cop<'a> for EmptyInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node
            .ancestors()
            .find(|ancestor| ancestor.is(Kind::Array))
            .is_some_and(Node::is_percent_literal)
        {
            return;
        }
        for begin in node.child_nodes().filter(|child| child.is(Kind::Begin)) {
            if begin.child_nodes().all(is_nothing) {
                cx.add(begin, "Empty interpolation detected.", |fix| {
                    fix.remove(begin);
                });
            }
        }
    }
}
