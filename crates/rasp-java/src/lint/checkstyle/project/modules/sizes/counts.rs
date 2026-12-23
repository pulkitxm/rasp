use std::collections::BTreeMap;

use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::super::naming::scope::{
    Access, Allowed, access, has_annotation, in_interface, is_overridden,
};
use crate::lint::checkstyle::tree::{Kind, Ref};

const TYPES: [Kind; 7] = [
    Kind::ClassDef,
    Kind::EnumConstantDef,
    Kind::EnumDef,
    Kind::InterfaceDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
    Kind::CompactCompilationUnit,
];

const CONTAINERS: [Kind; 6] = [
    Kind::CtorDef,
    Kind::MethodDef,
    Kind::InstanceInit,
    Kind::StaticInit,
    Kind::CompactCtorDef,
    Kind::Lambda,
];

pub(super) fn parameters(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 7);
    let kinds = options.tokens(&[Kind::MethodDef, Kind::CtorDef], &[]);
    let ignores_overridden = options.flag("ignoreOverriddenMethods", false);
    let ignored = options.words("ignoreAnnotatedBy", "");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) {
                continue;
            }
            let Some(list) = source.child(at, Kind::Parameters) else {
                continue;
            };
            let count = count(source, list, Kind::ParameterDef);
            if count > max
                && !(ignores_overridden && is_overridden(source, at))
                && !ignored.iter().any(|name| has_annotation(source, at, name))
                && let Some(name) = source.child(at, Kind::Ident)
            {
                let message = format!("{count} parameters, the limit is {max}");
                found.node(source, name, message);
            }
        }
    })
}

fn count(source: &Source<'_, '_>, list: Ref, kind: Kind) -> usize {
    let children = source.tree.children(list);
    children.filter(|child| source.kind(*child) == kind).count()
}

pub(super) fn record_components(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 8);
    drop(options.tokens(&[Kind::RecordDef], &[]));
    let allowed = Allowed::from_list(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if source.kind(at) != Kind::RecordDef {
                continue;
            }
            let Some(list) = source.child(at, Kind::RecordComponents) else {
                continue;
            };
            let count = count(source, list, Kind::RecordComponentDef);
            if count > max && allowed.has(record_access(source, at)) {
                let message = format!("{count} record components, the limit is {max}");
                found.node(source, at, message);
            }
        }
    })
}

fn record_access(source: &Source<'_, '_>, record: Ref) -> Access {
    let is_nested = |outer| in_interface(source, outer);
    match access(source, record) {
        Access::Package if source.parent(record).is_some_and(is_nested) => Access::Public,
        access => access,
    }
}

pub(super) fn outer_types(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 1);
    Box::new(move |source, found| {
        let root = source.tree.root();
        if source.kind(root) == Kind::CompactCompilationUnit {
            return;
        }
        let types = source.tree.children(root);
        let count = types
            .filter(|child| TYPES.contains(&source.kind(*child)))
            .count();
        if count > max {
            let message = format!("{count} types at the top of the file, the limit is {max}");
            found.node(source, root, message);
        }
    })
}

pub(super) fn methods(options: &mut Options<'_>) -> Check {
    let total = options.number("maxTotal", 100);
    let limits = [
        (Access::Public, options.number("maxPublic", 100), "public"),
        (
            Access::Protected,
            options.number("maxProtected", 100),
            "protected",
        ),
        (
            Access::Package,
            options.number("maxPackage", 100),
            "package",
        ),
        (
            Access::Private,
            options.number("maxPrivate", 100),
            "private",
        ),
    ];
    let kinds = options.tokens(&TYPES, &[]);
    Box::new(move |source, found| {
        let mut owners: BTreeMap<Ref, [usize; 4]> = BTreeMap::new();
        for at in source.tree.walk() {
            if source.kind(at) == Kind::MethodDef
                && let Some(owner) = method_owner(source, at)
                && kinds.has(source.kind(owner))
            {
                let counts = owners.entry(owner).or_default();
                *access(source, at).pick(counts.each_mut()) += 1;
            }
        }
        for (owner, counts) in owners {
            for (access, max, word) in limits {
                let count = access.pick(counts);
                if count > max {
                    let message = format!("{count} {word} methods, the limit is {max}");
                    found.node(source, owner, message);
                }
            }
            let count: usize = counts.iter().sum();
            if count > total {
                let message = format!("{count} methods, the limit is {total}");
                found.node(source, owner, message);
            }
        }
    })
}

fn method_owner(source: &Source<'_, '_>, method: Ref) -> Option<Ref> {
    let parent = source.parent(method)?;
    if source.kind(parent) == Kind::Objblock {
        source.parent(parent)
    } else {
        Some(parent)
    }
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
pub(super) fn statements(options: &mut Options<'_>) -> Check {
    let max = options.number("max", 30);
    let kinds = options.tokens(&CONTAINERS, &[]);
    Box::new(move |source, found| {
        let mut counts: BTreeMap<Ref, usize> = BTreeMap::new();
        for at in source.tree.walk() {
            if source.kind(at) != Kind::Slist {
                continue;
            }
            let mut above = source.tree.ancestors(at);
            let owner = above.find(|above| CONTAINERS.contains(&source.kind(*above)));
            if let Some(owner) = owner {
                *counts.entry(owner).or_default() += source.tree.children(at).count() / 2;
            }
        }
        for (owner, count) in counts {
            if count > max && kinds.has(source.kind(owner)) {
                let message = format!("{count} statements, the limit is {max}");
                found.node(source, owner, message);
            }
        }
    })
}
