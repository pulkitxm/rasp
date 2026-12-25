use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(RedundantAssignment),
    ..CopDef::new("Style/RedundantAssignment")
};

struct RedundantAssignment;

fn redundant_assignment(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let reference = node.last_child().node().filter(|n| n.is(Kind::Lvar))?;
    let assignment = reference
        .left_sibling()
        .node()
        .filter(|n| n.is(Kind::Lvasgn) && n.sym(0) == reference.sym(0))?;
    Some((assignment, reference))
}

fn check_sequence<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some((assignment, reference)) = redundant_assignment(node) else {
        check_branch(cx, node.last_child().node());
        return;
    };
    let Some(expression) = assignment.expression() else {
        return;
    };
    cx.add(
        assignment,
        "Redundant assignment before returning detected.",
        |fix| {
            let lines = (assignment.first_line(), reference.first_line());
            if cx.comments_in_lines(lines.0, lines.1).is_empty() {
                fix.replace(assignment, expression.source());
                fix.remove(reference);
            }
        },
    );
}

fn check_branch<'a>(cx: &Cx<'a>, node: Option<Node<'a>>) {
    let Some(node) = node else {
        return;
    };
    match node.kind() {
        Kind::Case | Kind::CaseMatch => {
            for branch in node.when_branches() {
                check_branch(cx, branch.body());
            }
            check_branch(cx, node.else_branch());
        }
        Kind::If if !node.is_modifier_form() && !node.is_ternary() => {
            check_branch(cx, node.if_branch());
            check_branch(cx, node.else_branch());
        }
        Kind::Rescue | Kind::Resbody => {
            for child in node.child_nodes() {
                check_branch(cx, Some(child));
            }
        }
        Kind::Ensure => check_branch(cx, node.node(1)),
        Kind::Begin | Kind::Kwbegin => check_sequence(cx, node),
        _ => {}
    }
}

impl<'a> Cop<'a> for RedundantAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check_branch(cx, node.body());
    }
}
