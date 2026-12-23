use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};
pub(super) fn need_braces(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::LiteralDo,
            Kind::LiteralElse,
            Kind::LiteralFor,
            Kind::LiteralIf,
            Kind::LiteralWhile,
        ],
        &[Kind::LiteralCase, Kind::LiteralDefault, Kind::Lambda],
    );
    let allows_line = options.flag("allowSingleLineStatement", false);
    let allows_empty = options.flag("allowEmptyLoopBody", false);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let kind = source.kind(at);
            if kinds.has(kind)
                && needs_braces(source, at)
                && !(allows_empty && is_empty_loop(source, at))
                && !(allows_line && is_single_line(source, at))
            {
                let name = source.text(at);
                found.node(source, at, format!("'{name}' needs braces around its body"));
            }
        }
    })
}

fn needs_braces(source: &Source<'_, '_>, at: Ref) -> bool {
    match source.kind(at) {
        Kind::LiteralElse => !source.has(at, Kind::Slist) && !source.has(at, Kind::LiteralIf),
        Kind::LiteralCase | Kind::LiteralDefault => {
            let Some(body) = source.next(at) else {
                return false;
            };
            match source.kind(body) {
                Kind::Slist => !source.is(source.first(body), Kind::Slist),
                Kind::Lambda => !source.is(source.next(body), Kind::Slist),
                _ => false,
            }
        }
        Kind::Lambda => {
            source.parent_kind(at) != Some(Kind::SwitchRule) && !source.has(at, Kind::Slist)
        }
        _ => !source.has(at, Kind::Slist),
    }
}

fn is_empty_loop(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(source.kind(at), Kind::LiteralFor | Kind::LiteralWhile)
        && source.has(at, Kind::EmptyStat)
}

fn is_single_line(source: &Source<'_, '_>, at: Ref) -> bool {
    let kind = source.kind(at);
    let is_statement = matches!(
        kind,
        Kind::LiteralIf | Kind::LiteralWhile | Kind::LiteralDo | Kind::LiteralFor
    );
    if is_statement && source.parent_kind(at) != Some(Kind::Slist) {
        return false;
    }
    let last = source.last(at);
    let end = match kind {
        Kind::LiteralIf if source.is(last, Kind::LiteralElse) => {
            last.and_then(|last| source.previous(last))
        }
        Kind::LiteralDo | Kind::LiteralElse => source.first(at),
        Kind::LiteralWhile => {
            let close = source.child(at, Kind::Rparen);
            let body = close.and_then(|close| source.next(close));
            body.filter(|body| source.kind(*body) == Kind::Expr)
                .or(close)
        }
        Kind::LiteralFor if source.is(last, Kind::EmptyStat) => return true,
        Kind::LiteralCase | Kind::LiteralDefault => {
            source
                .parent(at)
                .and_then(|group| match source.kind(group) {
                    Kind::SwitchRule => source.last(group),
                    _ => source.last(source.last(group)?),
                })
        }
        Kind::Lambda => last.map(|last| source.deep_last(last)),
        _ => last,
    };
    let start = match kind {
        Kind::LiteralIf => source.child(at, Kind::Expr).unwrap_or(at),
        _ => at,
    };
    end.is_none_or(|end| source.line(end) == source.line(start))
}
