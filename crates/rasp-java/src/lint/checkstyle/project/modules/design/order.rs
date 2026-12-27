use std::collections::{BTreeMap, BTreeSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    StaticFields,
    Fields,
    Constructors,
    Methods,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Access {
    Public,
    Protected,
    Package,
    Private,
}

#[derive(Clone, Copy)]
struct State {
    part: Part,
    access: Access,
}

const START: State = State {
    part: Part::StaticFields,
    access: Access::Public,
};

pub(super) fn declaration_order(options: &mut Options<'_>) -> Check {
    let ignores_constructors = options.flag("ignoreConstructors", false);
    let ignores_modifiers = options.flag("ignoreModifiers", false);
    Box::new(move |source, found| {
        let mut states: BTreeMap<Ref, State> = BTreeMap::new();
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for at in source.tree.walk() {
            let part = match source.kind(at) {
                Kind::VariableDef if source.has_modifier(at, Kind::LiteralStatic) => {
                    Part::StaticFields
                }
                Kind::VariableDef => Part::Fields,
                Kind::CtorDef | Kind::CompactCtorDef => Part::Constructors,
                Kind::MethodDef => Part::Methods,
                _ => continue,
            };
            let body = source.parent(at).filter(|body| {
                matches!(
                    source.kind(*body),
                    Kind::Objblock | Kind::CompactCompilationUnit
                )
            });
            let Some(body) = body else {
                continue;
            };
            let state = states.entry(body).or_insert(START);
            let is_late = part < state.part;
            if part > state.part {
                *state = State {
                    part,
                    access: Access::Public,
                };
            }
            let is_wrong = match part {
                Part::Methods => false,
                Part::Constructors => is_late && !ignores_constructors,
                Part::StaticFields | Part::Fields => {
                    _ = names.insert(source.name(at));
                    let access = access(source, at);
                    let is_hidden = access < state.access;
                    state.access = state.access.max(access);
                    let is_misplaced = is_late || (is_hidden && !mentions(source, at, &names));
                    is_misplaced && (!ignores_modifiers || state.part > Part::Fields)
                }
            };
            if is_wrong {
                found.node(source, at, "Move this declaration further up");
            }
        }
    })
}

fn is_body(source: &Source<'_, '_>, at: Ref) -> bool {
    matches!(
        source.kind(at),
        Kind::Objblock | Kind::CompilationUnit | Kind::CompactCompilationUnit
    )
}

fn access(source: &Source<'_, '_>, field: Ref) -> Access {
    let owner = source.parent(field).and_then(|body| source.parent(body));
    let is_implicit = source.is(owner, Kind::InterfaceDef) || source.is(owner, Kind::AnnotationDef);
    if source.has_modifier(field, Kind::LiteralPrivate) {
        Access::Private
    } else if source.has_modifier(field, Kind::LiteralProtected) {
        Access::Protected
    } else if is_implicit || source.has_modifier(field, Kind::LiteralPublic) {
        Access::Public
    } else {
        Access::Package
    }
}

fn mentions(source: &Source<'_, '_>, field: Ref, names: &BTreeSet<&str>) -> bool {
    let mut open: Vec<Ref> = source.child(field, Kind::Assign).into_iter().collect();
    while let Some(at) = open.pop() {
        if source.kind(at) == Kind::Ident && names.contains(source.text(at)) {
            return true;
        }
        open.extend(source.children(at));
    }
    false
}

const INNER_TYPES: [Kind; 3] = [Kind::ClassDef, Kind::InterfaceDef, Kind::RecordDef];

const BLOCKS: [Kind; 6] = [
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::CompactCtorDef,
    Kind::InstanceInit,
    Kind::StaticInit,
    Kind::Lambda,
];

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
