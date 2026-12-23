use super::super::printing::{length, print};
use super::super::project::Check;
use super::super::report::{Kind, report};
use super::super::tree;
use super::super::types::Ty;
use super::super::{File, Violation};
use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;

const USELESS: Kind = ("UselessParentheses", 4);
const LONGEST: usize = 50;
const DOTS: &str = "...";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Necessity {
    Always,
    Never,
    Clarifying,
    Balancing,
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

pub(super) fn useless(file: &File<'_>, found: &mut Vec<Violation>) {
    removable(file, &[Necessity::Never], found);
}

pub(crate) fn useless_parentheses(options: &mut Options<'_>) -> Check {
    let mut reported = vec![Necessity::Never];
    if !options.flag("ignoreClarifying", true) {
        reported.push(Necessity::Clarifying);
    }
    if !options.flag("ignoreBalancing", true) {
        reported.push(Necessity::Balancing);
    }
    Box::new(move |file, found| removable(file, &reported, found))
}

fn removable(file: &File<'_>, reported: &[Necessity], found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Parenthesized { expr } = node.data else {
            continue;
        };
        if matches!(file.data(expr), Data::Parenthesized { .. }) {
            continue;
        }
        let depth = depth(file, expr);
        if depth == 0 || !reported.contains(&needed(file, expr)) {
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
    let mut short = String::new();
    for c in text.chars() {
        if c.len_utf16() > left {
            short.extend((left > 0).then_some('?'));
            break;
        }
        left -= c.len_utf16();
        short.push(c);
    }
    short
}

pub(crate) fn depth(file: &File<'_>, inner: Id) -> usize {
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

pub(crate) const fn precedence(data: &Data<'_>) -> Option<u8> {
    match data {
        Data::Binary { op, .. } => Some(op.precedence()),
        Data::InstanceOf { .. } => Some(BinaryOp::Less.precedence()),
        _ => None,
    }
}

pub(crate) fn needed(file: &File<'_>, inner: Id) -> Necessity {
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
            std::cmp::Ordering::Equal => tied(file, (inner, data), at, (above, outer)),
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
    at: Id,
    (above, outer): (Id, &Data<'_>),
) -> Necessity {
    let Data::Binary { op, right, .. } = outer else {
        return Necessity::Never;
    };
    let inner_op = match data {
        Data::Binary { op, .. } => Some(*op),
        _ => None,
    };
    let type_of = |id: Id| file.types().type_of(id);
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
                let (outer, inner) = (type_of(above), type_of(inner));
                let is_floating = matches!(inner, Ty::FLOAT | Ty::DOUBLE);
                definitely(outer.is_primitive() != inner.is_primitive() || is_floating)
            }
            _ => Necessity::Always,
        };
    }
    if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
        && matches!(file.data(*right), Data::Parenthesized { .. })
    {
        return Necessity::Balancing;
    }
    if *op == BinaryOp::Plus && inner_op.is_some_and(is_sum) {
        return if type_of(inner).is_numeric() && !type_of(above).is_numeric() {
            Necessity::Clarifying
        } else {
            Necessity::Never
        };
    }
    Necessity::Never
}
