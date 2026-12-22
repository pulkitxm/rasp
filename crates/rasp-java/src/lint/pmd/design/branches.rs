use super::super::codestyle::{depth, precedence};
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::{File, Violation};
use crate::ast::{BinaryOp, Data, Id, LiteralKind, UnaryOp};

const BOOLEAN_RETURNS: Kind = ("SimplifyBooleanReturns", 3);

pub fn boolean_returns(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::If {
            condition,
            then,
            otherwise,
        } = node.data
        else {
            continue;
        };
        let otherwise = otherwise.or_else(|| following(file, id));
        let is_return = |id: Id| matches!(file.data(id), Data::Return { .. });
        let is_plain =
            is_return(then) || matches!(tree::block(file, then), Some([only]) if is_return(*only));
        let returned = |id| returned(file, id);
        let (true, Some(then), Some(otherwise)) =
            (is_plain, returned(then), otherwise.and_then(returned))
        else {
            continue;
        };
        if !is_boolean(file, then) {
            continue;
        }
        let fix = match (literal(file, then), literal(file, otherwise)) {
            (Some(true), Some(false)) => Some("return {condition};".to_owned()),
            (Some(false), Some(true)) => Some("return !{condition};".to_owned()),
            (Some(value), Some(_)) => Some(format!("return {value};")),
            (None, None) => {
                are_complements(file, then, otherwise).then(|| "return {condition};".to_owned())
            }
            (value, other) => joined(file, condition, (then, value), (otherwise, other)),
        };
        if let Some(fix) = fix {
            let message = format!("This if statement can be replaced by `{fix}`");
            report(file, found, BOOLEAN_RETURNS, tree::span(file, id), message);
        }
    }
}

fn joined(
    file: &File<'_>,
    condition: Id,
    (then, value): (Id, Option<bool>),
    (otherwise, other): (Id, Option<bool>),
) -> Option<String> {
    let is_and = value == Some(false) || other == Some(false);
    let op = if is_and { BinaryOp::And } else { BinaryOp::Or };
    let (branch, shown) = if value.is_some() {
        (otherwise, "{elseBranch}")
    } else {
        (then, "{thenBranch}")
    };
    let is_negated = value == Some(false) || other == Some(true);
    let condition = tree::strip(file, condition);
    if (is_negated && needs_parentheses_negated(file, condition))
        || needs_parentheses_under(file, condition, op)
        || needs_parentheses_under(file, branch, op)
    {
        return None;
    }
    let negation = if is_negated { "!" } else { "" };
    let op = op.text();
    Some(format!("return {negation}{{condition}} {op} {shown};"))
}

fn following(file: &File<'_>, id: Id) -> Option<Id> {
    let (Data::Block { statements, .. } | Data::Case { statements, .. }) =
        file.data(file.parent(id)?)
    else {
        return None;
    };
    let index = statements.binary_search_by_key(&file.ast[id].start, |id| file.ast[*id].start);
    statements.get(index.ok()? + 1).copied()
}

fn returned(file: &File<'_>, mut id: Id) -> Option<Id> {
    loop {
        match file.data(id) {
            Data::Return { expr } => return expr.map(|expr| tree::strip(file, expr)),
            Data::Block { statements, .. } => match statements.as_slice() {
                [only] => id = *only,
                _ => return None,
            },
            _ => return None,
        }
    }
}

fn literal(file: &File<'_>, id: Id) -> Option<bool> {
    if !tree::is_literal(file, id, LiteralKind::Boolean) {
        return None;
    }
    let (start, end) = tree::span(file, id);
    Some(file.text(start, end) == "true")
}

fn is_boolean(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Literal {
            kind: LiteralKind::Boolean,
        }
        | Data::InstanceOf { .. }
        | Data::Unary {
            op: UnaryOp::Not, ..
        } => true,
        Data::Binary { op, .. } => matches!(
            op,
            BinaryOp::Or
                | BinaryOp::And
                | BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        ),
        Data::TypeCast { ty, .. } => {
            matches!(file.data(*ty), Data::PrimitiveType { name: "boolean" })
        }
        _ => false,
    }
}

const fn is_tight(data: &Data<'_>) -> bool {
    matches!(
        data,
        Data::Identifier { .. }
            | Data::MemberSelect { .. }
            | Data::MethodInvocation { .. }
            | Data::NewClass { .. }
            | Data::NewArray { .. }
            | Data::ArrayAccess { .. }
            | Data::MemberReference { .. }
            | Data::Literal { .. }
            | Data::TypeCast { .. }
    )
}

fn needs_parentheses_negated(file: &File<'_>, id: Id) -> bool {
    let mut pending = vec![id];
    while let Some(id) = pending.pop() {
        let id = tree::strip(file, id);
        let data = file.data(id);
        if is_tight(data) || depth(file, id) > 0 {
            continue;
        }
        match data {
            Data::Unary {
                op: UnaryOp::Not, ..
            } => {}
            Data::Binary { op, left, right } => match op {
                BinaryOp::And | BinaryOp::Or => pending.extend([*left, *right]),
                BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual => {}
                _ => return true,
            },
            _ => return true,
        }
    }
    false
}

fn needs_parentheses_under(file: &File<'_>, id: Id, op: BinaryOp) -> bool {
    let data = file.data(id);
    let binds_tighter = precedence(data).is_some_and(|rank| rank > op.precedence());
    !(is_tight(data) || matches!(data, Data::Unary { .. }) || binds_tighter)
}

fn are_complements(file: &File<'_>, one: Id, two: Id) -> bool {
    match (file.data(one), file.data(two)) {
        (
            Data::Unary {
                op: UnaryOp::Not,
                expr,
            },
            _,
        ) => are_equal(file, *expr, two),
        (
            _,
            Data::Unary {
                op: UnaryOp::Not,
                expr,
            },
        ) => are_equal(file, one, *expr),
        (
            Data::Binary { op, left, right },
            Data::Binary {
                op: other,
                left: other_left,
                right: other_right,
            },
        ) => {
            matches!(
                (op, other),
                (BinaryOp::Equal, BinaryOp::NotEqual) | (BinaryOp::NotEqual, BinaryOp::Equal)
            ) && are_equal(file, *left, *other_left)
                && are_equal(file, *right, *other_right)
        }
        _ => false,
    }
}

fn are_equal(file: &File<'_>, one: Id, two: Id) -> bool {
    let tokens = |id: Id| {
        let (start, end) = tree::span(file, tree::outermost(file, id));
        file.tokens(start, end)
    };
    let (one, two) = (tokens(one), tokens(two));
    one.len() == two.len()
        && one
            .iter()
            .zip(two)
            .all(|(one, two)| file.token_text(*one) == file.token_text(*two))
}
