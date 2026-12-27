use std::collections::{BTreeMap, BTreeSet};

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn parameters<'a>(
    source: &'a Source<'_, '_>,
    method: Ref,
) -> impl Iterator<Item = Ref> + 'a {
    let all = source.child(method, Kind::Parameters);
    all.into_iter()
        .flat_map(|all| source.children(all))
        .filter(|at| source.kind(*at) == Kind::ParameterDef)
}

pub(super) fn is_equals(source: &Source<'_, '_>, method: Ref) -> bool {
    let mut parameters = parameters(source, method);
    let (Some(parameter), None) = (parameters.next(), parameters.next()) else {
        return false;
    };
    let Some(ty) = source.child(parameter, Kind::Type) else {
        return false;
    };
    let name = source.first(ty).map(|name| source.dotted(name));
    source.name(method) == "equals"
        && !source.has_modifier(method, Kind::LiteralStatic)
        && matches!(name.as_deref(), Some("Object" | "java.lang.Object"))
        && !source.has(ty, Kind::ArrayDeclarator)
}

fn has_body(source: &Source<'_, '_>, method: Ref) -> bool {
    source.has(method, Kind::Slist) || source.has_modifier(method, Kind::LiteralNative)
}

pub(super) fn equals_hash_code(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let mut pairs: BTreeMap<Option<Ref>, [Option<Ref>; 2]> = BTreeMap::new();
        for at in source.all(Kind::MethodDef) {
            if !has_body(source, at) {
                continue;
            }
            let pair = pairs.entry(source.parent(at)).or_default();
            if is_equals(source, at) {
                pair[0] = Some(at);
            } else if source.name(at) == "hashCode" && parameters(source, at).next().is_none() {
                pair[1] = Some(at);
            }
        }
        for pair in pairs.into_values() {
            match pair {
                [Some(at), None] => found.node(source, at, "Define `hashCode` next to `equals`"),
                [None, Some(at)] => found.node(source, at, "Define `equals` next to `hashCode`"),
                _ => {}
            }
        }
    })
}

pub(super) fn covariant_equals(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for body in source.all(Kind::Objblock) {
            let is_checked = matches!(
                source.parent_kind(body),
                Some(Kind::ClassDef | Kind::LiteralNew | Kind::EnumDef | Kind::RecordDef)
            );
            if !is_checked {
                continue;
            }
            let methods = || {
                source.children(body).filter(|at| {
                    source.kind(*at) == Kind::MethodDef
                        && source.name(*at) == "equals"
                        && has_body(source, *at)
                })
            };
            if methods().any(|method| is_equals(source, method)) {
                continue;
            }
            for method in methods() {
                if parameters(source, method).count() == 1
                    && !source.has_modifier(method, Kind::LiteralStatic)
                    && let Some(name) = source.child(method, Kind::Ident)
                {
                    found.node(source, name, "Override `equals(Object)` too");
                }
            }
        }
    })
}

fn is_plain(source: &Source<'_, '_>, method: Ref, name: &str) -> bool {
    let parameters = source.child(method, Kind::Parameters);
    source.name(method) == name && !parameters.is_some_and(|all| source.has_children(all))
}

pub(super) fn no_clone(_: &mut Options<'_>) -> Check {
    forbid("clone")
}

pub(super) fn no_finalizer(_: &mut Options<'_>) -> Check {
    forbid("finalize")
}

fn forbid(name: &'static str) -> Check {
    Box::new(move |source, found| {
        for method in source.all(Kind::MethodDef) {
            if is_plain(source, method, name) {
                found.node(source, method, format!("Do not declare `{name}`"));
            }
        }
    })
}

pub(super) fn super_clone(_: &mut Options<'_>) -> Check {
    demand_super("clone")
}

pub(super) fn super_finalize(_: &mut Options<'_>) -> Check {
    demand_super("finalize")
}

fn demand_super(name: &'static str) -> Check {
    Box::new(move |source, found| {
        let calls: BTreeSet<Ref> = source
            .all(Kind::LiteralSuper)
            .filter(|at| calls_method(source, *at, name))
            .filter_map(|at| source.above(at, &[Kind::MethodDef, Kind::Objblock]))
            .collect();
        for method in source.all(Kind::MethodDef) {
            let owner = source.parent(method).and_then(|body| source.parent(body));
            let is_checked = is_plain(source, method, name)
                && !source.has_modifier(method, Kind::LiteralNative)
                && !source.is(owner, Kind::InterfaceDef);
            if is_checked
                && !calls.contains(&method)
                && let Some(at) = source.child(method, Kind::Ident)
            {
                found.node(source, at, format!("Call `super.{name}()`"));
            }
        }
    })
}

fn calls_method(source: &Source<'_, '_>, at: Ref, name: &str) -> bool {
    let Some(parent) = source.parent(at) else {
        return false;
    };
    if source.first(parent) != Some(at) || source.name(parent) != name {
        return false;
    }
    if source.kind(parent) == Kind::MethodRef {
        return true;
    }
    let call = source
        .parent(parent)
        .filter(|call| source.kind(*call) == Kind::MethodCall);
    let arguments = call.and_then(|call| source.child(call, Kind::Elist));
    arguments.is_some_and(|arguments| !source.has_children(arguments))
}
