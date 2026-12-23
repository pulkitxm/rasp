use std::collections::HashSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::unwrapped;

pub(super) fn when_should_be_used(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for rule in source.all(Kind::SwitchRule) {
            let label = source.child(rule, Kind::LiteralCase);
            let block = source.child(rule, Kind::Slist);
            if let (Some(label), Some(block)) = (label, block)
                && has_pattern(source, label)
                && has_lone_condition(source, block)
            {
                found.node(source, label, "Move the condition to `when`");
            }
        }
    })
}

fn has_pattern(source: &Source<'_, '_>, label: Ref) -> bool {
    source.children(label).any(|child| {
        matches!(
            source.kind(child),
            Kind::PatternDef | Kind::PatternVariableDef | Kind::RecordPatternDef
        )
    })
}

fn has_lone_condition(source: &Source<'_, '_>, block: Ref) -> bool {
    let mut conditions = 0;
    for statement in source.children(block) {
        match source.kind(statement) {
            Kind::LiteralIf if !source.has(statement, Kind::LiteralElse) => conditions += 1,
            Kind::EmptyStat | Kind::LiteralBreak | Kind::Rcurly => {}
            _ => return false,
        }
    }
    conditions == 1
}

pub(super) fn unnecessary_null_check(_: &mut Options<'_>) -> Check {
    let joins = [Kind::Land, Kind::Lor];
    Box::new(move |source, found| {
        for root in source.all(Kind::Land) {
            if source
                .parent_kind(root)
                .is_some_and(|kind| joins.contains(&kind))
            {
                continue;
            }
            let mut tested: HashSet<&str> = operands(source, root, &joins)
                .into_iter()
                .filter(|at| source.kind(*at) == Kind::LiteralInstanceof)
                .filter_map(|test| ident(source, unwrapped(source, source.first(test))))
                .collect();
            for operand in operands(source, root, &[Kind::Land]) {
                if let Some(name) = checked_for_null(source, operand)
                    && tested.remove(name)
                {
                    let message = format!("`instanceof` covers the null check of `{name}`");
                    found.text(source.leftmost(operand), message);
                }
            }
        }
    })
}

fn operands(source: &Source<'_, '_>, root: Ref, joins: &[Kind]) -> Vec<Ref> {
    let mut operands = Vec::new();
    let mut rest = vec![root];
    while let Some(at) = rest.pop() {
        if joins.contains(&source.kind(at)) {
            let first = rest.len();
            rest.extend(source.children(at));
            if let Some(added) = rest.get_mut(first..) {
                added.reverse();
            }
        } else {
            operands.push(at);
        }
    }
    operands
}

fn checked_for_null<'s>(source: &Source<'_, 's>, at: Ref) -> Option<&'s str> {
    if source.kind(at) != Kind::NotEqual {
        return None;
    }
    let (first, last) = (source.first(at), source.last(at));
    if source.is(last, Kind::LiteralNull) {
        return ident(source, first);
    }
    ident(source, last).filter(|_| source.is(first, Kind::LiteralNull))
}

fn ident<'s>(source: &Source<'_, 's>, at: Option<Ref>) -> Option<&'s str> {
    at.filter(|at| source.kind(*at) == Kind::Ident)
        .map(|at| source.text(at))
}
