use rustc_hash::FxHashSet;

use crate::ast::{LocKey, Node};
use crate::cops::shared::element_line_breaks::heredocs;
use crate::kind::Kind;
use crate::variables::capture_names;

fn assigned_by(part: Node<'_>) -> Vec<&str> {
    match part.kind() {
        Kind::Lvasgn | Kind::MatchVar => part.sym(0).into_iter().collect(),
        Kind::MatchWithLvasgn => part.node(0).map(capture_names).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn names<'a>(node: Node<'a>, is_used: impl Fn(Node<'a>) -> bool) -> FxHashSet<&'a str> {
    node.each_node()
        .filter(|part| is_used(*part))
        .filter_map(|part| match part.kind() {
            Kind::Send => Some(part.method_name()),
            _ => part.sym(0),
        })
        .collect()
}

fn assigned(node: Node<'_>) -> FxHashSet<&str> {
    node.each_node().flat_map(assigned_by).collect()
}

fn is_name(part: Node<'_>) -> bool {
    part.is(Kind::Send) && part.receiver().is_none() && !part.has_arguments()
}

fn is_visible(name: Node<'_>, node: Node<'_>, scope: Node<'_>) -> bool {
    name.ancestors()
        .take_while(|ancestor| !ancestor.same(scope))
        .all(|ancestor| {
            !ancestor.is_any_block()
                || (ancestor.begin_pos() <= node.begin_pos()
                    && node.end_pos() <= ancestor.end_pos())
        })
}

fn is_assigned_before(node: Node<'_>, name: &str) -> bool {
    let scope = node
        .ancestors()
        .find(|ancestor| {
            ancestor.is_any_def() || ancestor.is_any(&[Kind::Class, Kind::Module, Kind::Sclass])
        })
        .or_else(|| node.ancestors().last());
    scope.is_some_and(|scope| {
        scope
            .descendants()
            .filter(|part| part.end_pos() <= node.begin_pos())
            .any(|part| {
                let is_argument = part.parent().is_some_and(|parent| parent.is(Kind::Args))
                    && part.sym(0) == Some(name);
                (is_argument || assigned_by(part).contains(&name)) && is_visible(part, node, scope)
            })
    })
}

#[must_use]
pub fn calls_assigned_name(node: Node<'_>) -> bool {
    !names(node, is_name).is_disjoint(&assigned(node))
}

fn is_declared_first<'a>(branch: Node<'a>, name: &str) -> bool {
    branch
        .each_node()
        .filter(|part| {
            (part.is(Kind::Lvar) && part.sym(0) == Some(name)) || assigned_by(*part).contains(&name)
        })
        .min_by_key(|part| part.begin_pos())
        .is_none_or(|part| {
            part.is_any(&[Kind::Lvasgn, Kind::MatchWithLvasgn])
                && (part.same(branch)
                    || part
                        .ancestors()
                        .take_while(|ancestor| !ancestor.same(branch))
                        .chain([branch])
                        .all(|ancestor| !ancestor.is_any_block()))
        })
}

fn is_declared_in_condition(node: Node<'_>, name: &str) -> bool {
    node.condition().is_some_and(|condition| {
        let mut parts = condition.each_node();
        parts.any(|part| assigned_by(part).contains(&name) && is_visible(part, node, node))
    })
}

fn keeps_names<'a>(
    first: Option<Node<'a>>,
    second: Option<Node<'a>>,
    is_known: impl Fn(&str) -> bool,
) -> bool {
    let Some((first, second)) = first.zip(second) else {
        return true;
    };
    let (assigned_first, assigned_second) = (assigned(first), assigned(second));
    let calls_variable =
        !assigned_second.is_empty() && !names(first, is_name).is_disjoint(&assigned_second);
    let reads_variable = !assigned_first.is_empty()
        && names(second, |part| part.is(Kind::Lvar))
            .intersection(&assigned_first)
            .any(|name| !is_declared_first(second, name) && !is_known(name));
    !calls_variable && !reads_variable
}

#[must_use]
pub fn can_reorder(node: Node<'_>, first: Option<Node<'_>>, second: Option<Node<'_>>) -> bool {
    keeps_names(first, second, |name| is_assigned_before(node, name))
}

#[must_use]
pub fn can_swap_branches(node: Node<'_>) -> bool {
    let has_text_below = |branch: Option<Node<'_>>| {
        branch.is_some_and(|branch| {
            let mut texts = heredocs(branch).filter_map(|heredoc| heredoc.loc(LocKey::HeredocBody));
            texts.any(|text| text.begin_pos() >= node.end_pos())
        })
    };
    if has_text_below(node.if_branch()) && has_text_below(node.else_branch()) {
        return false;
    }
    keeps_names(node.if_branch(), node.else_branch(), |name| {
        is_assigned_before(node, name) || is_declared_in_condition(node, name)
    })
}
