use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::unwrapped;

fn is_literal(source: &Source<'_, '_>, at: Option<Ref>) -> bool {
    source.is(at, Kind::LiteralTrue) || source.is(at, Kind::LiteralFalse)
}

pub(super) fn simplify_boolean_expression(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.tree.walk() {
            let is_long = match source.kind(at) {
                Kind::Equal | Kind::NotEqual | Kind::Lnot | Kind::Land | Kind::Lor => source
                    .children(at)
                    .any(|child| is_literal(source, Some(child))),
                Kind::Question => is_plain_choice(source, at),
                _ => false,
            };
            if is_long {
                found.node(source, at, "Shorten this boolean expression");
            }
        }
    })
}

fn is_plain_choice(source: &Source<'_, '_>, question: Ref) -> bool {
    let condition = unwrapped(source, source.first(question));
    let colon = source.child(question, Kind::Colon);
    let other = unwrapped(source, colon.and_then(|colon| source.next(colon)));
    let chosen = std::iter::successors(condition, |at| source.next(*at))
        .skip(1)
        .find(|at| !matches!(source.kind(*at), Kind::Lparen | Kind::Rparen));
    is_literal(source, condition) || (is_literal(source, chosen) && is_literal(source, other))
}

pub(super) fn simplify_boolean_return(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::LiteralIf) {
            let otherwise = source.child(at, Kind::LiteralElse);
            let then = source
                .child(at, Kind::Rparen)
                .and_then(|end| source.next(end));
            if let Some(otherwise) = otherwise
                && returns_literal(source, then)
                && returns_literal(source, source.first(otherwise))
            {
                found.node(source, at, "Return the condition instead of a literal");
            }
        }
    })
}

fn returns_literal(source: &Source<'_, '_>, body: Option<Ref>) -> bool {
    let statement = match body {
        Some(block) if source.kind(block) == Kind::Slist => source.first(block),
        _ => body,
    };
    let leaves =
        source.is(statement, Kind::LiteralReturn) || source.is(statement, Kind::LiteralYield);
    let value = statement
        .and_then(|at| source.first(at))
        .filter(|at| source.kind(*at) == Kind::Expr)
        .and_then(|value| source.first(value));
    leaves && is_literal(source, value)
}
