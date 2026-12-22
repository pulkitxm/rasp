use super::super::printing::{length, print};
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::{File, Violation};
use crate::ast::{BinaryOp, Data, Id, LiteralKind};

const USELESS: Kind = ("UselessParentheses", 4);
const LONGEST: usize = 50;
const DOTS: &str = "...";
const DEEPEST: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Necessity {
    Always,
    Never,
    Clarifying,
    Undecided,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sum {
    Text,
    Integral,
    Floating,
    Number,
}

const fn necessary(is_necessary: bool) -> Necessity {
    if is_necessary {
        Necessity::Always
    } else {
        Necessity::Clarifying
    }
}

const fn definitely(is_necessary: bool) -> Necessity {
    if is_necessary {
        Necessity::Always
    } else {
        Necessity::Never
    }
}

pub fn useless(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Parenthesized { expr } = node.data else {
            continue;
        };
        if matches!(file.data(expr), Data::Parenthesized { .. }) {
            continue;
        }
        let depth = depth(file, expr);
        if depth == 0 || needed(file, expr) != Necessity::Never {
            continue;
        }
        let mut snippet = print(file, expr, LONGEST);
        if length(&snippet) > LONGEST {
            snippet = shortened(&snippet);
            snippet.push_str(DOTS);
        }
        let what = if depth > 1 { "Duplicate" } else { "Useless" };
        let message = format!("{what} parentheses around `{snippet}`.");
        report(file, found, USELESS, tree::location(file, expr), message);
    }
}

fn shortened(text: &str) -> String {
    let mut left = LONGEST - DOTS.len();
    text.chars()
        .take_while(|c| {
            let fits = c.len_utf16() <= left;
            left = if fits { left - c.len_utf16() } else { 0 };
            fits
        })
        .collect()
}

pub fn depth(file: &File<'_>, inner: Id) -> usize {
    let outermost = tree::outermost(file, inner);
    if outermost == inner {
        return 0;
    }
    let above = file.ancestors(inner);
    1 + above.take_while(|above| *above != outermost).count()
}

const fn is_primary(data: &Data<'_>) -> bool {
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
    )
}

const fn is_unary(data: &Data<'_>) -> bool {
    matches!(data, Data::Unary { .. } | Data::TypeCast { .. })
}

fn is_negative(file: &File<'_>, id: Id) -> bool {
    let start = file.ast[id].start;
    matches!(file.data(id), Data::Literal { .. })
        && file.source.as_bytes().get(start as usize) == Some(&b'-')
}

const fn is_assignment(data: &Data<'_>) -> bool {
    matches!(
        data,
        Data::Assignment { .. } | Data::CompoundAssignment { .. }
    )
}

pub fn precedence(data: &Data<'_>) -> Option<u8> {
    match data {
        Data::Binary { op, .. } => Some(op.precedence()),
        Data::InstanceOf { .. } => Some(BinaryOp::Less.precedence()),
        _ => None,
    }
}

pub fn needed(file: &File<'_>, inner: Id) -> Necessity {
    if depth(file, inner) > 1 {
        return Necessity::Never;
    }
    let at = tree::outermost(file, inner);
    let Some(above) = file.parent(at) else {
        return Necessity::Never;
    };
    let outer = file.data(above);
    let is_operand = match outer {
        Data::MethodInvocation { .. } => false,
        Data::NewClass { enclosing, .. } => *enclosing == Some(at),
        Data::NewArray { dimensions, .. } => !dimensions.contains(&at),
        Data::Assignment { .. } => !file
            .parent(above)
            .is_some_and(|owner| matches!(file.data(owner), Data::Annotation { .. })),
        Data::Parenthesized { .. } => file
            .parent(above)
            .is_some_and(|owner| matches!(file.data(owner), Data::SwitchExpression { .. })),
        _ => outer.is_expression(),
    };
    let data = file.data(inner);
    let is_negative = is_negative(file, inner);
    if !is_operand || (is_primary(data) && !is_negative) {
        return Necessity::Never;
    }
    let is_initializer = matches!(outer, Data::NewArray { .. });
    let is_outer_primary = is_primary(outer) && !is_initializer;
    let outer_switch = matches!(outer, Data::Parenthesized { .. });
    match data {
        Data::SwitchExpression { .. } => {
            let is_index = matches!(outer, Data::ArrayAccess { index, .. } if *index == at);
            return definitely(is_outer_primary && !is_index);
        }
        _ if matches!(outer, Data::Lambda { .. }) => {
            let is_in_conditional = || {
                matches!(
                    tree::parent_data(file, above),
                    Some(Data::Conditional { .. })
                )
            };
            return definitely(matches!(data, Data::Conditional { .. }) && is_in_conditional());
        }
        Data::Conditional { .. } => {
            return match outer {
                Data::Conditional { otherwise, .. } => necessary(*otherwise != at),
                _ => necessary(!is_assignment(outer)),
            };
        }
        Data::Lambda { .. } => {
            return match outer {
                Data::Conditional { .. } => Necessity::Clarifying,
                _ => definitely(!is_assignment(outer)),
            };
        }
        _ => {}
    }
    if is_assignment(data) {
        return definitely(!is_assignment(outer));
    }
    if is_negative || is_unary(data) {
        return if is_unary(outer) {
            Necessity::Never
        } else {
            necessary(is_outer_primary)
        };
    }
    let (Some(inner_rank), false) = (precedence(data), outer_switch) else {
        return Necessity::Clarifying;
    };
    if let Some(outer_rank) = precedence(outer) {
        return match outer_rank.cmp(&inner_rank) {
            std::cmp::Ordering::Greater => Necessity::Always,
            std::cmp::Ordering::Less => Necessity::Clarifying,
            std::cmp::Ordering::Equal => tied(file, (inner, data), (at, outer)),
        };
    }
    if is_assignment(outer) {
        return Necessity::Never;
    }
    necessary(is_unary(outer) || is_outer_primary)
}

fn tied(
    file: &File<'_>,
    (inner, data): (Id, &Data<'_>),
    (at, outer): (Id, &Data<'_>),
) -> Necessity {
    let Data::Binary { op, left, right } = outer else {
        return Necessity::Never;
    };
    let inner_op = match data {
        Data::Binary { op, .. } => Some(*op),
        _ => None,
    };
    let is_sum = |op: BinaryOp| matches!(op, BinaryOp::Plus | BinaryOp::Minus);
    if *right == at {
        return match inner_op {
            Some(
                BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::And
                | BinaryOp::Or,
            ) => Necessity::Never,
            Some(BinaryOp::Multiply) => definitely(*op != BinaryOp::Multiply),
            Some(inner_op) if is_sum(inner_op) && *op == BinaryOp::Plus => {
                match (sum(file, inner, 0), sum(file, *left, 0)) {
                    (Some(Sum::Text), _) | (Some(Sum::Integral), Some(Sum::Integral)) => {
                        Necessity::Never
                    }
                    (Some(Sum::Floating), _) | (Some(_), Some(Sum::Text)) => Necessity::Always,
                    _ => Necessity::Undecided,
                }
            }
            _ => Necessity::Always,
        };
    }
    if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
        && matches!(file.data(*right), Data::Parenthesized { .. })
    {
        return Necessity::Clarifying;
    }
    if *op == BinaryOp::Plus && inner_op.is_some_and(is_sum) {
        return match (sum(file, inner, 0), sum(file, *right, 0)) {
            (Some(Sum::Text), _) => Necessity::Never,
            (_, Some(Sum::Integral | Sum::Floating | Sum::Number)) => Necessity::Never,
            (Some(_), Some(Sum::Text)) => Necessity::Clarifying,
            _ => Necessity::Undecided,
        };
    }
    Necessity::Never
}

fn sum(file: &File<'_>, id: Id, depth: u32) -> Option<Sum> {
    if depth > DEEPEST {
        return None;
    }
    let of = |id: Id| sum(file, id, depth + 1);
    match file.data(id) {
        Data::Parenthesized { expr } => of(*expr),
        Data::Literal { kind } => match kind {
            LiteralKind::Int | LiteralKind::Long | LiteralKind::Char => Some(Sum::Integral),
            LiteralKind::Float | LiteralKind::Double => Some(Sum::Floating),
            LiteralKind::String | LiteralKind::TextBlock => Some(Sum::Text),
            LiteralKind::Boolean | LiteralKind::Null => None,
        },
        Data::Unary { expr, op } if !matches!(op, crate::ast::UnaryOp::Not) => {
            of(*expr).or(Some(Sum::Number))
        }
        Data::TypeCast { ty, .. } => match file.data(*ty) {
            Data::PrimitiveType { name: "boolean" } => None,
            Data::PrimitiveType {
                name: "float" | "double",
            } => Some(Sum::Floating),
            Data::PrimitiveType { .. } => Some(Sum::Integral),
            _ => None,
        },
        Data::Binary { op, left, right } => match op {
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight => {
                Some(Sum::Integral)
            }
            BinaryOp::Plus => match (of(*left), of(*right)) {
                (Some(Sum::Text), _) | (_, Some(Sum::Text)) => Some(Sum::Text),
                (Some(left), Some(right)) => Some(widest(left, right)),
                _ => None,
            },
            BinaryOp::Minus | BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Remainder => {
                let left = of(*left).unwrap_or(Sum::Number);
                Some(widest(left, of(*right).unwrap_or(Sum::Number)))
            }
            _ => None,
        },
        _ => None,
    }
}

const fn widest(left: Sum, right: Sum) -> Sum {
    match (left, right) {
        (Sum::Floating, _) | (_, Sum::Floating) => Sum::Floating,
        (Sum::Integral, Sum::Integral) => Sum::Integral,
        _ => Sum::Number,
    }
}
