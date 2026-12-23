use crate::ast::{BinaryOp, Data, Flags, Id, LiteralKind, UnaryOp};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};
use std::collections::{BTreeMap, BTreeSet};

const LABEL: Kind = ("NonCaseLabelInSwitch", 3);
const NULL_CHECK: Kind = ("MisplacedNullCheck", 3);
const UNCONDITIONAL: Kind = ("UnconditionalIfStatement", 3);

pub(super) fn labeled_in_switch(file: &File<'_>, found: &mut Vec<Violation>) {
    if !file
        .nodes()
        .any(|(_, node)| matches!(node.data, Data::Labeled { .. }))
    {
        return;
    }
    let nearest = tree::nearest(file, |_, data| {
        matches!(data, Data::Switch { .. } | Data::SwitchExpression { .. })
    });
    for (id, node) in file.nodes() {
        if matches!(node.data, Data::Labeled { .. }) && tree::lookup(&nearest, id).is_some() {
            let message = "A non-case label was present in a switch statement or expression";
            report(file, found, LABEL, tree::span(file, id), message);
        }
    }
}

pub(super) fn misplaced_null_check(file: &File<'_>, found: &mut Vec<Violation>) {
    let sides = [
        (BinaryOp::And, BinaryOp::NotEqual, BinaryOp::Or),
        (BinaryOp::Or, BinaryOp::Equal, BinaryOp::And),
    ];
    for (chain, comparison, excluded) in sides {
        let mut excluding = None;
        for (id, node) in file.nodes() {
            if !matches!(node.data, Data::Binary { op, .. } if op == chain)
                || is_left_of(file, id, chain)
            {
                continue;
            }
            let operands = operands(file, id, chain);
            let checks = |id: &Id| checked(file, *id, comparison).is_some();
            if !operands.iter().skip(1).any(checks) {
                continue;
            }
            let excluding = excluding.get_or_insert_with(|| {
                tree::nearest(
                    file,
                    |_, data| matches!(data, Data::Binary { op, .. } if *op == excluded),
                )
            });
            let mut used = BTreeSet::new();
            for operand in operands {
                if let Some((variable, name)) = checked(file, operand, comparison)
                    && used.contains(name)
                {
                    let message = format!(
                        "The null check here is misplaced; if the variable '{name}' is null there will be a NullPointerException"
                    );
                    let span = tree::location(file, variable);
                    report(file, found, NULL_CHECK, span, message);
                }
                for id in tree::descendants(file, operand, true) {
                    if tree::lookup(excluding, id).is_none() && is_qualifier(file, id) {
                        used.extend(tree::accessed(file, id));
                    }
                }
            }
        }
    }
}

fn is_left_of(file: &File<'_>, id: Id, chain: BinaryOp) -> bool {
    matches!(tree::parent_data(file, id), Some(Data::Binary { op, left, .. })
        if *op == chain && tree::strip(file, *left) == id)
}

fn operands(file: &File<'_>, id: Id, chain: BinaryOp) -> Vec<Id> {
    let mut found = Vec::new();
    let mut at = id;
    while let Data::Binary { op, left, right } = file.data(at) {
        if *op != chain {
            break;
        }
        found.push(tree::strip(file, *right));
        at = tree::strip(file, *left);
    }
    found.push(at);
    found.reverse();
    found
}

fn checked<'s>(file: &File<'s>, id: Id, comparison: BinaryOp) -> Option<(Id, &'s str)> {
    let Data::Binary { op, left, right } = tree::stripped(file, id) else {
        return None;
    };
    if *op != comparison {
        return None;
    }
    let is_null = |id: Id| tree::is_literal(file, id, LiteralKind::Null);
    let other = if is_null(*left) {
        *right
    } else if is_null(*right) {
        *left
    } else {
        return None;
    };
    let other = tree::strip(file, other);
    tree::accessed(file, other).map(|name| (other, name))
}

fn is_qualifier(file: &File<'_>, id: Id) -> bool {
    matches!(tree::parent_data(file, id), Some(Data::MemberSelect { expr, name })
        if tree::strip(file, *expr) == id && !matches!(*name, "class" | "this" | "super"))
}

pub(super) fn unconditional_if(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Do not use if statements that are always true or always false";
    let mut counts = None;
    for (id, node) in file.nodes() {
        let Data::If { condition, .. } = node.data else {
            continue;
        };
        let condition = tree::strip(file, condition);
        let mut innermost = condition;
        while let Some(expr) = tree::negated(file, innermost) {
            innermost = expr;
        }
        if tree::is_literal(file, innermost, LiteralKind::Boolean) {
            report(file, found, UNCONDITIONAL, tree::span(file, id), message);
            continue;
        }
        let tested = match file.data(condition) {
            Data::Unary {
                op: UnaryOp::Not,
                expr,
            } => tree::strip(file, *expr),
            _ => condition,
        };
        let Some(name) = tree::accessed(file, tested) else {
            continue;
        };
        let counts = counts.get_or_insert_with(|| accesses(file));
        let block = tree::lookup(&counts.0, tested);
        let is_only = block.is_some_and(|block| counts.1.get(&(block, name)) == Some(&1));
        if is_only && is_set_before(file, id, name) {
            let span = tree::location(file, tested);
            report(file, found, UNCONDITIONAL, span, message);
        }
    }
}

type Accesses<'s> = (Vec<Option<Id>>, BTreeMap<(Id, &'s str), usize>);

fn accesses<'s>(file: &File<'s>) -> Accesses<'s> {
    let mut outermost: Vec<Option<Id>> = vec![None; file.ast.len()];
    let mut counts = BTreeMap::new();
    for (id, node) in file.nodes() {
        let above = file
            .parent(id)
            .and_then(|above| tree::lookup(&outermost, above));
        let is_block = matches!(node.data, Data::Block { .. });
        let block = above.or_else(|| is_block.then_some(id));
        if let Some(slot) = outermost.get_mut(id.0 as usize) {
            *slot = block;
        }
        if let (Some(block), Some(name)) = (block, tree::accessed(file, id)) {
            *counts.entry((block, name)).or_default() += 1;
        }
    }
    (outermost, counts)
}

fn is_set_before(file: &File<'_>, id: Id, name: &str) -> bool {
    let mut at = Some(id);
    while let Some(here) = at {
        let above = file.parent(here);
        if matches!(file.data(here), Data::If { .. })
            && let Some(above) = above
        {
            let siblings = match file.data(above) {
                Data::Block { statements, .. } | Data::Case { statements, .. } => {
                    statements.as_slice()
                }
                _ => &[],
            };
            let mut before = siblings.iter().take_while(|sibling| **sibling != here);
            if before.any(|sibling| is_boolean_constant(file, *sibling, name)) {
                return true;
            }
        }
        at = above;
    }
    false
}

fn is_boolean_constant(file: &File<'_>, id: Id, name: &str) -> bool {
    tree::variable(file, id).is_some_and(|variable| {
        variable.name == name
            && !tree::explicit(file, id, Flags::FINAL)
            && variable
                .ty
                .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "boolean" }))
            && variable
                .init
                .is_some_and(|init| tree::is_literal(file, init, LiteralKind::Boolean))
    })
}
