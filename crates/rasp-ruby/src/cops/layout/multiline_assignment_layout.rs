use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::extract_rhs;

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
    make: |_| Box::new(MultilineAssignmentLayout),
    ..CopDef::new("Layout/MultilineAssignmentLayout")
};

struct MultilineAssignmentLayout;

fn is_supported(rhs: Node<'_>, cx: &Cx<'_>) -> bool {
    let name = if rhs.is_any_block() {
        "block"
    } else {
        rhs.kind().name()
    };
    cx.config
        .strings("SupportedTypes")
        .iter()
        .any(|kind| kind == name || kind == rhs.kind().name())
}

impl<'a> Cop<'a> for MultilineAssignmentLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(rhs), Some(operator)) = (extract_rhs(node), node.loc_operator()) else {
            return;
        };
        if (node.is(Kind::Send) && !operator.is("=")) || !is_supported(rhs, cx) {
            return;
        }
        let starts_on_line = !rhs.is(Kind::Block)
            || rhs
                .loc_begin()
                .is_some_and(|begin| begin.line() == node.first_line());
        if rhs.is_single_line() && starts_on_line {
            return;
        }
        let same_line = operator.line() == rhs.first_line();
        match cx.style() {
            "new_line" if same_line => {
                cx.add(
                    node,
                    "Right hand side of multi-line assignment is on the same line as the \
                     assignment operator `=`.",
                    |fix| fix.insert_after(operator, "\n"),
                );
            }
            "same_line" if !same_line => {
                cx.add(
                    node,
                    "Right hand side of multi-line assignment is not on the same line as the \
                     assignment operator `=`.",
                    |fix| {
                        fix.replace(cx.range(operator.end_pos(), rhs.begin_pos()), " ");
                    },
                );
            }
            _ => {}
        }
    }
}
