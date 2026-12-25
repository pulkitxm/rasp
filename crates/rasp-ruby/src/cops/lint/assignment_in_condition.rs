use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::safe_assignment::*;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Until, Kind::While, Kind::If],
    autocorrect: true,
    make: |_| Box::new(AssignmentInCondition),
    ..CopDef::new("Lint/AssignmentInCondition")
};

struct AssignmentInCondition;

fn is_skipped(node: Node<'_>, safe: bool) -> bool {
    (node.is_call() && !node.is_assignment_method())
        || is_empty_condition(node)
        || (safe && is_safe_assignment(node))
}

fn is_discarded(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.is(Kind::Begin) && parent.child_count() > 1)
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, safe: bool) {
    if node.is_any_block() || node.is(Kind::Defined) {
        return;
    }
    if node.is(Kind::Begin) || node.kind().is_equals_asgn() || node.is_call() {
        if is_skipped(node, safe) {
            return;
        }
        if let Some(operator) = node
            .loc_operator()
            .filter(|_| !node.is(Kind::Begin) && !is_discarded(node))
        {
            let message = if cx.all.has_extension("standard") {
                "Wrap assignment in parentheses if intentional"
            } else if safe {
                "Use `==` if you meant to do a comparison or wrap the expression in parentheses to \
                 indicate you meant to assign in a condition."
            } else {
                "Use `==` if you meant to do a comparison or move the assignment up out of the \
                 condition."
            };
            cx.add(operator, message, |fix| {
                if safe {
                    fix.wrap(node, "(", ")");
                }
            });
        }
    }
    for child in node.child_nodes() {
        check(cx, child, safe);
    }
}

impl<'a> Cop<'a> for AssignmentInCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(condition) = node.condition() {
            check(cx, condition, is_safe_assignment_allowed(cx));
        }
    }
}
