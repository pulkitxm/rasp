use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::extract_rhs;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Csend,
        Kind::AndAsgn,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    make: |_| Box::new(AmbiguousAssignment),
    ..CopDef::new("Lint/AmbiguousAssignment")
};

struct AmbiguousAssignment;

fn intended(source: &str) -> Option<&'static str> {
    Some(match source {
        "=-" => "-=",
        "=+" => "+=",
        "=*" => "*=",
        "=!" => "!=",
        _ => return None,
    })
}

impl<'a> Cop<'a> for AmbiguousAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(rhs), Some(operator)) = (extract_rhs(node), node.loc_operator()) else {
            return;
        };
        let range = cx.range(operator.end_pos() - 1, rhs.begin_pos() + 1);
        if let Some(intended) = intended(range.source()) {
            let message = format!("Suspicious assignment detected. Did you mean `{intended}`?");
            cx.offense(range, message);
        }
    }
}
