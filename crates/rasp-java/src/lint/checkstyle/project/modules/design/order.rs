use std::collections::{BTreeMap, BTreeSet};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

const BLOCKS: [Kind; 6] = [
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::CompactCtorDef,
    Kind::InstanceInit,
    Kind::StaticInit,
    Kind::Lambda,
];
const INNER_TYPES: [Kind; 3] = [Kind::ClassDef, Kind::InterfaceDef, Kind::RecordDef];

fn is_body(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(
        source.kind(at),
        Kind::Objblock | Kind::CompilationUnit | Kind::CompactCompilationUnit
    )
}

pub(super) fn declaration_order(_: &mut Options<'_>) -> Check {
    Box::new(|_, _| {})
}

pub(super) fn inner_type_last(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for body in source.tree.walk() {
            if !is_body(source, body) || source.above(body, &BLOCKS).is_some() {
                continue;
            }
            let after = source
                .children(body)
                .skip_while(|at| !INNER_TYPES.contains(&source.kind(*at)));
            for at in after {
                let kind = source.kind(at);
                let is_member = BLOCKS.contains(&kind) || kind == Kind::VariableDef;
                if is_member {
                    found.node(source, at, "Declare the inner types after this member");
                }
            }
        }
    })
}
