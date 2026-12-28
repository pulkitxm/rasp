use super::super::super::super::tree::Kind;
use super::super::super::Check;
use super::super::super::options::Options;

pub(super) fn double_brace(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for creation in source.all(Kind::LiteralNew) {
            let Some(body) = source.child(creation, Kind::Objblock) else {
                continue;
            };
            let is_plain = source.children(body).all(|at| {
                matches!(
                    source.kind(at),
                    Kind::Lcurly | Kind::Rcurly | Kind::Semi | Kind::InstanceInit
                )
            });
            if is_plain && source.has(body, Kind::InstanceInit) {
                found.node(source, body, "Do not use double brace initialization");
            }
        }
    })
}

pub(super) fn plain_super_call(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for call in source.all(Kind::SuperCtorCall) {
            let arguments = source.child(call, Kind::Elist);
            let is_first = source.previous(call).is_none();
            let is_plain = source.is(source.first(call), Kind::Lparen);
            let is_empty = arguments.is_some_and(|list| !source.has_children(list));
            if is_first && is_plain && is_empty {
                found.node(source, call, "Remove this `super()` call");
            }
        }
    })
}
