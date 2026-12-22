use super::super::report::{Kind, report};
use super::super::tree;
use super::super::{File, Violation};
use super::Bindings;
use crate::ast::{BinaryOp, Data, Id, UnaryOp};
use std::collections::BTreeMap;

const SIMPLIFY: Kind = ("SimplifyConditional", 3);
const REMOVE: &str = "No need to check for null in the same expression as an instanceof";
const MOVE: &str =
    "Move the instanceof check and remove the unnecessary null check to simplify this conditional";

pub type Path<'s> = (Id, Vec<(&'s str, bool)>);

pub fn path<'s>(
    file: &File<'s>,
    names: &dyn Bindings,
    id: Id,
    is_subject: bool,
) -> Option<Path<'s>> {
    let mut segments = Vec::new();
    let mut at = tree::strip(file, id);
    loop {
        match file.data(at) {
            Data::Identifier { .. } => return Some((names.declaration(at)?, segments)),
            Data::MemberSelect { expr, name } => {
                let is_own = matches!(
                    tree::stripped(file, *expr),
                    Data::Identifier { name: "this" }
                );
                if is_own {
                    return (!is_subject)
                        .then(|| names.declaration(at))
                        .flatten()
                        .map(|field| (field, segments));
                }
                segments.push((name, true));
                at = tree::strip(file, *expr);
            }
            Data::MethodInvocation { .. } => {
                let (Some(target), name, []) = tree::called(file, at)? else {
                    return None;
                };
                if is_subject && !is_getter(name) {
                    return None;
                }
                segments.push((name, false));
                at = tree::strip(file, target);
            }
            _ => return None,
        }
    }
}

fn is_getter(name: &str) -> bool {
    let is_word = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|rest| rest.chars().next())
            .is_some_and(char::is_uppercase)
    };
    is_word("get") || is_word("is")
}

pub fn null_checked(file: &File<'_>, id: Id) -> Option<Id> {
    let mut at = tree::strip(file, id);
    while let Data::Unary {
        op: UnaryOp::Not,
        expr,
    } = file.data(at)
    {
        at = tree::strip(file, *expr);
    }
    let Data::Binary {
        op: BinaryOp::Equal | BinaryOp::NotEqual,
        left,
        right,
    } = file.data(at)
    else {
        return None;
    };
    let is_null =
        |id: Id| tree::is_literal(file, tree::strip(file, id), crate::ast::LiteralKind::Null);
    if is_null(*left) {
        Some(*right)
    } else {
        is_null(*right).then_some(*left)
    }
}

pub fn null_checks_with_instanceof(
    file: &File<'_>,
    names: &dyn Bindings,
    found: &mut Vec<Violation>,
) {
    let has_op = |id: Id, wanted: BinaryOp| matches!(file.data(id), Data::Binary { op, .. } if *op == wanted);
    for (id, node) in file.nodes() {
        let Data::Binary {
            op: op @ (BinaryOp::And | BinaryOp::Or),
            ..
        } = node.data
        else {
            continue;
        };
        if !tree::parent(file, id).is_some_and(|above| has_op(above, op)) {
            chain(file, names, &leaves(file, id, op), op, found);
        }
    }
}

fn leaves(file: &File<'_>, root: Id, wanted: BinaryOp) -> Vec<Id> {
    let mut leaves = Vec::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        let id = tree::strip(file, id);
        match file.data(id) {
            Data::Binary { op, left, right } if *op == wanted => pending.extend([*right, *left]),
            _ => leaves.push(id),
        }
    }
    leaves
}

fn chain(
    file: &File<'_>,
    names: &dyn Bindings,
    leaves: &[Id],
    op: BinaryOp,
    found: &mut Vec<Violation>,
) {
    let is_negated = op == BinaryOp::Or;
    let mut subjects: BTreeMap<Path<'_>, usize> = BTreeMap::new();
    for (index, leaf) in leaves.iter().enumerate() {
        let tested = if is_negated {
            tree::negated(file, *leaf)
        } else {
            Some(*leaf)
        };
        if let Some(tested) = tested
            && let Data::InstanceOf { expr, .. } = tree::stripped(file, tested)
            && let Some(path) = path(file, names, *expr, true)
        {
            subjects.entry(path).or_insert(index);
        }
    }
    if subjects.is_empty() {
        return;
    }
    let mut checks: BTreeMap<Path<'_>, Vec<usize>> = BTreeMap::new();
    for (index, leaf) in leaves.iter().enumerate() {
        if let Some(checked) = null_checked(file, *leaf)
            && let Some(path) = path(file, names, checked, false)
            && subjects.contains_key(&path)
        {
            checks.entry(path).or_default().push(index);
        }
    }
    for (path, checks) in checks {
        let Some(test) = subjects.get(&path).copied() else {
            continue;
        };
        let mut last_use = None;
        let first = checks.first().copied().unwrap_or(test);
        for index in first..test {
            if !checks.contains(&index)
                && leaves
                    .get(index)
                    .is_some_and(|leaf| mentions(file, names, *leaf, &path))
            {
                last_use = Some(index);
            }
        }
        for index in checks {
            let Some(leaf) = leaves.get(index).copied() else {
                continue;
            };
            let is_unequal = matches!(
                file.data(leaf),
                Data::Binary {
                    op: BinaryOp::NotEqual,
                    ..
                }
            );
            if is_unequal == is_negated {
                continue;
            }
            let is_blocked = last_use.is_some_and(|used| used > index);
            let message = if is_blocked { MOVE } else { REMOVE };
            report(file, found, SIMPLIFY, tree::location(file, leaf), message);
        }
    }
}

fn mentions(file: &File<'_>, names: &dyn Bindings, leaf: Id, wanted: &Path<'_>) -> bool {
    let is_wanted = |id: Id| {
        file.data(id).is_expression()
            && !matches!(file.data(id), Data::Parenthesized { .. })
            && path(file, names, id, false).as_ref() == Some(wanted)
    };
    let tested = tree::negated(file, leaf).unwrap_or(leaf);
    if let Data::InstanceOf { expr, .. } = tree::stripped(file, tested)
        && is_wanted(tree::strip(file, *expr))
    {
        return false;
    }
    is_wanted(leaf)
        || tree::descendants(file, leaf, false)
            .into_iter()
            .any(is_wanted)
}
