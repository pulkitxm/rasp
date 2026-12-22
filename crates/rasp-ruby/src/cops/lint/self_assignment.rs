use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Casgn,
    ],
    make: |_| Box::new(SelfAssignment),
    ..CopDef::new("Lint/SelfAssignment")
};

struct SelfAssignment;

const fn reader_kind(assignment: Kind) -> Option<Kind> {
    match assignment {
        Kind::Lvasgn => Some(Kind::Lvar),
        Kind::Ivasgn => Some(Kind::Ivar),
        Kind::Cvasgn => Some(Kind::Cvar),
        Kind::Gvasgn => Some(Kind::Gvar),
        _ => None,
    }
}

fn reads_variable(rhs: Node<'_>, lhs: Node<'_>) -> bool {
    reader_kind(lhs.kind()) == Some(rhs.kind()) && rhs.child(0) == lhs.child(0)
}

fn is_same_constant(lhs: Node<'_>, rhs: Node<'_>) -> bool {
    rhs.is(Kind::Const)
        && lhs.namespace() == rhs.namespace()
        && lhs.short_name() == rhs.short_name()
}

fn has_no_call(arguments: &[Node<'_>]) -> bool {
    !arguments.iter().any(|argument| argument.is_call())
}

fn is_key_assignment(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    let Some((value, keys)) = arguments.split_last() else {
        return false;
    };
    value.is_method("[]")
        && node.receiver() == value.receiver()
        && has_no_call(keys)
        && keys == value.arguments()
}

fn is_attribute_assignment(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    let [value] = arguments.as_slice() else {
        return false;
    };
    value.is_call()
        && !value.has_arguments()
        && node.receiver() == value.receiver()
        && node.method_name().strip_suffix('=') == Some(value.method_name())
}

fn is_self_assignment(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Send | Kind::Csend if node.is_method("[]=") => is_key_assignment(node),
        Kind::Send | Kind::Csend => node.is_assignment_method() && is_attribute_assignment(node),
        Kind::Casgn => node.rhs().is_some_and(|rhs| is_same_constant(node, rhs)),
        Kind::Masgn => is_multiple_self_assignment(node),
        Kind::OrAsgn | Kind::AndAsgn => {
            node.lhs()
                .zip(node.rhs())
                .is_some_and(|(lhs, rhs)| match lhs.kind() {
                    Kind::Casgn => is_same_constant(lhs, rhs),
                    Kind::Send | Kind::Csend => lhs == rhs && has_no_call(&lhs.arguments()),
                    _ => reads_variable(rhs, lhs),
                })
        }
        _ => node
            .rhs()
            .is_some_and(|rhs| reads_variable(rhs, node) && Some(rhs.source()) == node.sym(0)),
    }
}

fn is_multiple_self_assignment(node: Node<'_>) -> bool {
    let Some((lhs, rhs)) = node.lhs().zip(node.rhs()) else {
        return false;
    };
    rhs.is(Kind::Array)
        && lhs.child_count() == rhs.child_count()
        && lhs
            .child_nodes()
            .zip(rhs.child_nodes())
            .all(|(target, value)| reads_variable(value, target))
}

fn annotated_node(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        Kind::Send | Kind::Csend => node.receiver(),
        Kind::Masgn => node.masgn_assignments().first().copied(),
        Kind::OrAsgn | Kind::AndAsgn => node.lhs(),
        _ => node.rhs(),
    }
}

fn has_rbs_annotation<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    annotated_node(node).is_some_and(|annotated| {
        cx.comments_of(annotated)
            .iter()
            .any(|comment| comment.text().starts_with("#:"))
    })
}

impl<'a> Cop<'a> for SelfAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_self_assignment(node)
            && !(cx.config.truthy("AllowRBSInlineAnnotation") && has_rbs_annotation(cx, node))
        {
            cx.offense(node, "Self-assignment detected.");
        }
    }
}
