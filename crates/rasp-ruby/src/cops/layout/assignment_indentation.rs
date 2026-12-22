use crate::alignment::{Base, check_alignment};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{display_column, extract_rhs};

pub static COP: CopDef = CopDef {
    kinds: &[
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
    autocorrect: true,
    make: |_| Box::new(AssignmentIndentation),
    ..CopDef::new("Layout/AssignmentIndentation")
};

struct AssignmentIndentation;

impl<'a> Cop<'a> for AssignmentIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(operator), Some(rhs)) = (node.loc_operator(), extract_rhs(node)) else {
            return;
        };
        if operator.same_line(rhs.range()) {
            return;
        }
        let leftmost = node
            .parent()
            .filter(|parent| parent.first_line() == node.first_line() && parent.is_assignment())
            .unwrap_or(node);
        check_alignment(
            cx,
            &[rhs],
            Base::Column(display_column(leftmost.range()) + cx.indentation_width()),
            "Indent the first line of the right-hand-side of a multi-line assignment.",
        );
    }
}
