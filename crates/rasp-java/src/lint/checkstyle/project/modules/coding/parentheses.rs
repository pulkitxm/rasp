use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::source::Source;
use super::assignments::is_assignment;

const NAMES_AND_VALUES: [Kind; 10] = [
    Kind::Ident,
    Kind::NumDouble,
    Kind::NumFloat,
    Kind::NumInt,
    Kind::NumLong,
    Kind::StringLiteral,
    Kind::LiteralNull,
    Kind::LiteralFalse,
    Kind::LiteralTrue,
    Kind::TextBlockLiteralBegin,
];

const OPERATORS: [Kind; 34] = [
    Kind::Expr,
    Kind::Assign,
    Kind::BandAssign,
    Kind::BorAssign,
    Kind::BsrAssign,
    Kind::BxorAssign,
    Kind::DivAssign,
    Kind::MinusAssign,
    Kind::ModAssign,
    Kind::PlusAssign,
    Kind::SlAssign,
    Kind::SrAssign,
    Kind::StarAssign,
    Kind::Lambda,
    Kind::Land,
    Kind::Lor,
    Kind::LiteralInstanceof,
    Kind::Gt,
    Kind::Lt,
    Kind::Ge,
    Kind::Le,
    Kind::Equal,
    Kind::NotEqual,
    Kind::UnaryMinus,
    Kind::UnaryPlus,
    Kind::Inc,
    Kind::Dec,
    Kind::Lnot,
    Kind::Bnot,
    Kind::PostInc,
    Kind::PostDec,
    Kind::IndexOp,
    Kind::Dot,
    Kind::Typecast,
];

pub(super) fn unnecessary_parentheses(options: &mut Options<'_>) -> Check {
    let all: Vec<Kind> = NAMES_AND_VALUES.into_iter().chain(OPERATORS).collect();
    let kinds = options.tokens(&all, &[]);
    Box::new(move |source, found| {
        for at in source.tree.walk().filter(|at| kinds.has(source.kind(*at))) {
            if let Some(place) = unnecessary(source, &kinds, at) {
                found.node(source, place, "Drop these parentheses");
            }
        }
    })
}

fn unnecessary(source: &Source<'_, '_>, kinds: &Kinds, at: Ref) -> Option<Ref> {
    let kind = source.kind(at);
    match kind {
        Kind::Expr => {
            let inner = source
                .children(at)
                .find(|child| source.kind(*child) != Kind::Lparen)?;
            let is_told =
                NAMES_AND_VALUES.contains(&source.kind(inner)) && kinds.has(source.kind(inner));
            let first = source.first(at)?;
            (source.kind(first) == Kind::Lparen && !is_told).then_some(first)
        }
        Kind::Lambda => wraps_name(source, at).then_some(at),
        Kind::Ident | Kind::Dot | Kind::IndexOp => {
            let call = source.parent(at).filter(|call| {
                source.kind(*call) == Kind::MethodCall && source.first(*call) == Some(at)
            });
            let open = opening(source, call.unwrap_or(at))?;
            let is_condition = source.is(source.parent(open), Kind::Question)
                && source
                    .previous(open)
                    .is_none_or(|before| source.kind(before) == Kind::Lparen);
            match kind {
                Kind::Ident => Some(at),
                _ => (!is_condition).then_some(open),
            }
        }
        _ if NAMES_AND_VALUES.contains(&kind) => opening(source, at).map(|_| at),
        _ if is_assignment(kind) => source.is(source.last(at), Kind::Rparen).then_some(at),
        _ => {
            let open = opening(source, at)?;
            let above = source.parent(at).map(|above| source.kind(above))?;
            binds_tighter(kind, above).then_some(open)
        }
    }
}

fn opening(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    source
        .previous(at)
        .filter(|open| source.kind(*open) == Kind::Lparen)
        .filter(|_| source.is(source.next(at), Kind::Rparen))
}

fn wraps_name(source: &Source<'_, '_>, lambda: Ref) -> bool {
    let Some(all) = source.child(lambda, Kind::Parameters) else {
        return false;
    };
    let mut parameters = source.children(all);
    let (Some(parameter), None) = (parameters.next(), parameters.next()) else {
        return false;
    };
    let ty = source.child(parameter, Kind::Type);
    !ty.is_some_and(|ty| source.has_children(ty))
}

const fn binds_tighter(kind: Kind, above: Kind) -> bool {
    let is_loose = matches!(
        above,
        Kind::Lor | Kind::Gt | Kind::Lt | Kind::Ge | Kind::Le | Kind::LiteralInstanceof
    );
    let is_bitwise = matches!(above, Kind::Land | Kind::Band | Kind::Bor | Kind::Bxor);
    match kind {
        Kind::Lor => is_loose,
        Kind::Land => is_loose || matches!(above, Kind::Land),
        Kind::LiteralInstanceof
        | Kind::Gt
        | Kind::Lt
        | Kind::Ge
        | Kind::Le
        | Kind::Equal
        | Kind::NotEqual => is_loose || is_bitwise,
        Kind::Typecast => {
            is_loose
                || is_bitwise
                || matches!(
                    above,
                    Kind::Equal
                        | Kind::NotEqual
                        | Kind::Plus
                        | Kind::Minus
                        | Kind::Star
                        | Kind::Div
                        | Kind::Mod
                        | Kind::Sl
                        | Kind::Sr
                        | Kind::Bsr
                        | Kind::Lnot
                        | Kind::UnaryMinus
                        | Kind::UnaryPlus
                        | Kind::Bnot
                        | Kind::Inc
                        | Kind::Dec
                        | Kind::PostInc
                        | Kind::PostDec
                        | Kind::Typecast
                        | Kind::Question
                )
        }
        _ => is_loose || is_bitwise || matches!(above, Kind::Equal | Kind::NotEqual),
    }
}
