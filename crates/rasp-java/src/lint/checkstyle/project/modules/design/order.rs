use std::collections::{HashMap, HashSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::super::naming::scope::{Access, access};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    StaticVariable,
    InstanceVariable,
    Constructor,
    Method,
}

#[derive(Clone, Copy)]
struct Reached {
    part: Part,
    access: Access,
}

#[derive(Clone, Copy)]
struct Ignored {
    constructors: bool,
    modifiers: bool,
}

pub(super) fn declaration_order(options: &mut Options<'_>) -> Check {
    let ignored = Ignored {
        constructors: options.flag("ignoreConstructors", false),
        modifiers: options.flag("ignoreModifiers", false),
    };
    Box::new(move |source, found| {
        let mut bodies: HashMap<Ref, Reached> = HashMap::new();
        let mut fields: HashSet<&str> = HashSet::new();
        for member in source.tree.walk() {
            let Some(body) = source.parent(member).filter(|body| is_body(source, *body)) else {
                continue;
            };
            let reached = bodies.entry(body).or_insert(Reached {
                part: Part::StaticVariable,
                access: Access::Public,
            });
            let wrong = match source.kind(member) {
                Kind::VariableDef => {
                    _ = fields.insert(source.name(member));
                    field(source, member, reached, ignored, &fields)
                }
                Kind::CtorDef | Kind::CompactCtorDef => {
                    let is_late = reached.part > Part::Constructor;
                    reached.part = reached.part.max(Part::Constructor);
                    (is_late && !ignored.constructors).then_some("Constructor")
                }
                Kind::MethodDef => {
                    reached.part = Part::Method;
                    None
                }
                _ => None,
            };
            if let Some(wrong) = wrong {
                found.node(source, member, format!("{wrong} definition in wrong order."));
            }
        }
    })
}

fn field(
    source: &Source<'_, '_>,
    field: Ref,
    reached: &mut Reached,
    ignored: Ignored,
    fields: &HashSet<&str>,
) -> Option<&'static str> {
    let misplaced = if source.has_modifier(field, Kind::LiteralStatic) {
        let allowed = if ignored.modifiers {
            Part::InstanceVariable
        } else {
            Part::StaticVariable
        };
        (reached.part > allowed).then_some("Static variable")
    } else if reached.part == Part::StaticVariable {
        reached.part = Part::InstanceVariable;
        reached.access = Access::Public;
        None
    } else {
        (reached.part > Part::InstanceVariable).then_some("Instance variable")
    };
    if ignored.modifiers {
        return misplaced;
    }
    let own = access(source, field);
    if own >= reached.access {
        reached.access = own;
        return misplaced;
    }
    misplaced.or_else(|| (!refers_to(source, field, fields)).then_some("Variable access"))
}

fn refers_to(source: &Source<'_, '_>, field: Ref, fields: &HashSet<&str>) -> bool {
    let Some(value) = source.child(field, Kind::Assign) else {
        return false;
    };
    let mut within = std::iter::successors(Some(value), |at| {
        source.first(*at).or_else(|| {
            std::iter::successors(Some(*at), |done| source.parent(*done))
                .take_while(|done| *done != value)
                .find_map(|done| source.next(done))
        })
    });
    within.any(|at| source.kind(at) == Kind::Ident && fields.contains(source.text(at)))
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
