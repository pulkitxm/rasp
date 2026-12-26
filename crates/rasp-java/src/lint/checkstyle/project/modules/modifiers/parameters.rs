use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Check;

const PRIMITIVES: [Kind; 8] = [
    Kind::LiteralByte,
    Kind::LiteralShort,
    Kind::LiteralInt,
    Kind::LiteralLong,
    Kind::LiteralFloat,
    Kind::LiteralDouble,
    Kind::LiteralChar,
    Kind::LiteralBoolean,
];

pub(super) fn final_parameters(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[Kind::MethodDef, Kind::CtorDef],
        &[
            Kind::LiteralCatch,
            Kind::ForEachClause,
            Kind::PatternVariableDef,
        ],
    );
    let ignores_primitives = options.flag("ignorePrimitiveTypes", false);
    let ignores_unnamed = options.flag("ignoreUnnamedParameters", true);
    Box::new(move |source, found| {
        for at in source.tree.walk().filter(|at| kinds.has(source.kind(*at))) {
            for parameter in declared(source, at) {
                let is_ignored = source.has_modifier(parameter, Kind::Final)
                    || source.has(parameter, Kind::LiteralThis)
                    || (ignores_primitives && is_primitive(source, parameter))
                    || (ignores_unnamed && source.name(parameter) == "_");
                if !is_ignored {
                    let name = source.name(parameter);
                    let first = source.leftmost(parameter);
                    found.token(first, format!("Make `{name}` final"));
                }
            }
        }
    })
}

fn declared(source: &Source<'_, '_>, at: Ref) -> Vec<Ref> {
    let (list, kind) = match source.kind(at) {
        Kind::PatternVariableDef => return vec![at],
        Kind::LiteralCatch => (Some(at), Kind::ParameterDef),
        Kind::ForEachClause => (Some(at), Kind::VariableDef),
        _ if !source.has(at, Kind::Slist) => return Vec::new(),
        _ => (source.child(at, Kind::Parameters), Kind::ParameterDef),
    };
    list.into_iter()
        .flat_map(|list| source.children(list))
        .filter(|child| source.kind(*child) == kind)
        .collect()
}

fn is_primitive(source: &Source<'_, '_>, parameter: Ref) -> bool {
    let ty = source.child(parameter, Kind::Type);
    ty.is_some_and(|ty| {
        PRIMITIVES.iter().any(|kind| source.has(ty, *kind))
            && !source.has(ty, Kind::ArrayDeclarator)
    })
}
