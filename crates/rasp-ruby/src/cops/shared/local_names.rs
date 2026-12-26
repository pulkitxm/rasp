use std::collections::HashSet;

use crate::ast::Node;
use crate::kind::Kind;

fn names<'a>(node: Node<'a>, is_used: impl Fn(Node<'a>) -> bool) -> HashSet<&'a str> {
    node.each_node()
        .filter(|part| is_used(*part))
        .filter_map(|part| match part.kind() {
            Kind::Send => Some(part.method_name()),
            _ => part.sym(0),
        })
        .collect()
}

fn assigned(node: Node<'_>) -> HashSet<&str> {
    names(node, |part| part.is_any(&[Kind::Lvasgn, Kind::MatchVar]))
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
            .filter(|part| part.end_pos() <= node.begin_pos() && part.sym(0) == Some(name))
            .any(|part| {
                let is_argument = part.parent().is_some_and(|parent| parent.is(Kind::Args));
                (is_argument || part.is_any(&[Kind::Lvasgn, Kind::MatchVar]))
                    && is_visible(part, node, scope)
            })
    })
}

#[must_use]
pub fn calls_assigned_name(node: Node<'_>) -> bool {
    !names(node, is_name).is_disjoint(&assigned(node))
}

#[must_use]
pub fn can_reorder(node: Node<'_>, first: Option<Node<'_>>, second: Option<Node<'_>>) -> bool {
    let Some((first, second)) = first.zip(second) else {
        return true;
    };
    let (assigned_first, assigned_second) = (assigned(first), assigned(second));
    let calls_variable =
        !assigned_second.is_empty() && !names(first, is_name).is_disjoint(&assigned_second);
    let reads_variable = !assigned_first.is_empty()
        && names(second, |part| part.is(Kind::Lvar))
            .intersection(&assigned_first)
            .any(|name| !is_assigned_before(node, name));
    !calls_variable && !reads_variable
}
