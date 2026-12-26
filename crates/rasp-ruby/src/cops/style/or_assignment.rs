use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::If,
    ],
    autocorrect: true,
    make: |_| Box::new(OrAssignment),
    ..CopDef::new("Style/OrAssignment")
};

struct OrAssignment;

fn is_variable(node: Option<Node<'_>>, name: &str) -> bool {
    node.is_some_and(|node| node.kind().is_variable() && node.sym(0) == Some(name))
}

fn from_ternary(node: Node<'_>) -> Option<(&str, Node<'_>)> {
    let name = node.sym(0)?;
    let conditional = node.node(1).filter(|value| value.is(Kind::If))?;
    let is_matching =
        is_variable(conditional.node(0), name) && is_variable(conditional.node(1), name);
    conditional
        .node(2)
        .filter(|branch| is_matching && !branch.is(Kind::If))?;
    Some((name, conditional.else_branch()?))
}

fn from_unless(node: Node<'_>) -> Option<(&str, Node<'_>)> {
    let assignment = node.node(2).filter(|branch| {
        node.child(1).is_none()
            && branch.is_any(&[Kind::Lvasgn, Kind::Ivasgn, Kind::Cvasgn, Kind::Gvasgn])
    })?;
    let name = assignment.sym(0)?;
    is_variable(node.node(0), name).then_some((name, assignment.expression()?))
}

impl<'a> Cop<'a> for OrAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let found = if node.is(Kind::If) {
            from_unless(node)
        } else {
            from_ternary(node)
        };
        if let Some((name, default)) = found {
            cx.add(
                node,
                "Use the double pipe equals operator `||=` instead.",
                |fix| {
                    if !(cx.keeps_code() && node.is(Kind::If) && node.is_value_used()) {
                        fix.replace(node, format!("{name} ||= {}", default.source()));
                    }
                },
            );
        }
    }
}
