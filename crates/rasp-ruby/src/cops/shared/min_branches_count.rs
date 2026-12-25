use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

fn conditional_branch_count(node: Node<'_>) -> usize {
    std::iter::successors(Some(node), |node| {
        node.else_branch().filter(|branch| branch.is_elsif())
    })
    .count()
}

#[must_use]
pub fn has_min_branches_count(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let count = if node.is(Kind::Case) {
        node.when_branches().len()
    } else {
        conditional_branch_count(node)
    };
    let min = match cx.config.get("MinBranchesCount") {
        Some(value) if value.truthy() => value.as_int().and_then(|min| usize::try_from(min).ok()),
        _ => Some(3),
    };
    match min {
        Some(min) if min > 0 => count >= min,
        _ => {
            cx.abort();
            false
        }
    }
}
