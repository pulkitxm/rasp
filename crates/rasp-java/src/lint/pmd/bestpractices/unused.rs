use std::collections::{BTreeMap, HashSet};

use super::super::report::{Kind, report};
use super::super::tree::{self, Role, Visibility};
use super::super::types::{Constant, MethodId, Ty};
use super::super::{File, Violation};
use crate::ast::{Data, Flags, Id, Method};

const LOCAL: Kind = ("UnusedLocalVariable", 3);
const FIELD: Kind = ("UnusedPrivateField", 3);
const METHOD: Kind = ("UnusedPrivateMethod", 3);
const PARAMETER: Kind = ("UnusedFormalParameter", 3);

const USED_BY_CONTAINERS: [&str; 6] = [
    "java.lang.Deprecated",
    "jakarta.annotation.PostConstruct",
    "jakarta.annotation.PreDestroy",
    "javax.annotation.PostConstruct",
    "javax.annotation.PreDestroy",
    "lombok.EqualsAndHashCode.Include",
];

fn is_read(file: &File<'_>, usage: Id) -> bool {
    if !tree::is_written(file, usage) {
        return true;
    }
    tree::parent(file, usage).is_some_and(|above| {
        !matches!(file.data(above), Data::Assignment { .. })
            && !tree::parent(file, above).is_some_and(|owner| tree::is_statement(file, owner))
    })
}

fn is_never_read(file: &File<'_>, variable: Id) -> bool {
    let usages = file.types().usages(variable);
    !usages.iter().any(|usage| is_read(file, *usage))
}

pub(super) fn is_marked_unused(name: &str) -> bool {
    name.starts_with("ignored") || name.starts_with("unused") || name == "_"
}

pub(super) fn locals(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        let is_local = matches!(
            tree::role(file, id),
            Role::Local | Role::ForInit | Role::ForEach | Role::Resource | Role::Pattern
        );
        if is_local
            && variable.receiver_name.is_none()
            && !is_marked_unused(variable.name)
            && is_never_read(file, id)
        {
            let message = format!("Avoid unused local variables such as '{}'.", variable.name);
            report(file, found, LOCAL, tree::declared_span(file, id), message);
        }
    }
}

fn is_annotated(file: &File<'_>, modifiers: Id) -> bool {
    tree::annotations(file, modifiers).iter().any(|annotation| {
        !matches!(file.data(*annotation), Data::Annotation { ty, .. }
            if file.types().is_a(*ty, "java.lang.SuppressWarnings"))
    })
}

fn values(file: &File<'_>, arg: Id) -> Vec<Id> {
    match file.data(arg) {
        Data::NewArray {
            ty: None,
            initializers: Some(values),
            ..
        } => values.clone(),
        _ => vec![arg],
    }
}

fn named_by_annotations(file: &File<'_>, bare: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    for (id, node) in file.nodes() {
        let Data::Annotation { ty, args, .. } = &node.data else {
            continue;
        };
        let mut has_value = false;
        for arg in args {
            let (name, value) = match file.data(*arg) {
                Data::Assignment { target, value } => (tree::simple_name(file, *target), *value),
                _ => (Some("value"), *arg),
            };
            for value in values(file, value) {
                has_value |= name == Some("value");
                if let Some(folded) = file.types().constant(value)
                    && folded.is_constant
                    && let Constant::Text(text) = folded.value
                    && !text.is_empty()
                {
                    _ = names.insert(text.to_string());
                }
            }
        }
        if !has_value && file.types().is_a(*ty, bare) {
            let method = file
                .ancestors(id)
                .find_map(|above| tree::method(file, above).filter(|method| !method.constructor));
            names.extend(method.map(|method| method.name.to_owned()));
        }
    }
    names
}

fn binary_name(file: &File<'_>, member: Id) -> Option<String> {
    let class = tree::enclosing_class(file, member)?;
    let class = file.types().declared_class(class)?;
    Some(file.types().class(class).binary)
}

pub(super) fn private_fields(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut named = None;
    for (_, class) in tree::classes(file) {
        let mut candidates = Vec::new();
        for run in tree::runs(file, &class.members) {
            let fields: Vec<_> = run
                .iter()
                .filter_map(|id| Some((*id, tree::variable(file, *id)?)))
                .filter(|(_, field)| !field.enum_constant)
                .collect();
            let Some((first, field)) = fields.first() else {
                continue;
            };
            let is_ignored = fields.iter().any(|(_, field)| {
                matches!(field.name, "serialVersionUID" | "serialPersistentFields")
            });
            if tree::visibility(file, *first) != Visibility::Private
                || is_ignored
                || is_annotated(file, field.modifiers)
            {
                continue;
            }
            candidates.extend(
                fields
                    .into_iter()
                    .filter(|(id, _)| is_never_read(file, *id)),
            );
        }
        if candidates.is_empty() || is_annotated(file, class.modifiers) {
            continue;
        }
        let named = named.get_or_insert_with(|| {
            named_by_annotations(file, "org.junit.jupiter.params.provider.FieldSource")
        });
        for (id, field) in candidates {
            let binary = binary_name(file, id).unwrap_or_default();
            if named.contains(field.name) || named.contains(&format!("{binary}#{}", field.name)) {
                continue;
            }
            let message = format!("Avoid unused private fields such as '{}'.", field.name);
            report(file, found, FIELD, tree::declared_span(file, id), message);
        }
    }
}

fn is_exactly(file: &File<'_>, ty: Id, name: &str) -> bool {
    file.types().is_exactly(file.types().type_of(ty), name)
}

fn reads_serialized(file: &File<'_>, method: &Method<'_>) -> bool {
    method.name == "readObject"
        && matches!(method.throws.as_slice(), [thrown]
            if is_exactly(file, *thrown, "java.io.InvalidObjectException"))
        && matches!(method.params.as_slice(), [param]
            if is_exactly(file, *param, "java.io.ObjectInputStream"))
}

pub(super) fn parameters(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        if method.compact || tree::visibility(file, id) != Visibility::Private {
            continue;
        }
        let is_skipped = !method.constructor
            && (method.body.is_none()
                || tree::explicit(file, id, Flags::DEFAULT)
                || reads_serialized(file, method)
                || file.types().overridden(id).is_some());
        if is_skipped {
            continue;
        }
        let kind = if method.constructor {
            "constructor"
        } else {
            "method"
        };
        for param in &method.params {
            let Some(variable) = tree::variable(file, *param) else {
                continue;
            };
            if !is_marked_unused(variable.name) && is_never_read(file, *param) {
                let name = variable.name;
                let message = format!("Avoid unused {kind} parameters such as '{name}'.");
                let span = tree::declared_span(file, *param);
                report(file, found, PARAMETER, span, message);
            }
        }
    }
}

fn candidates<'s>(file: &File<'s>) -> BTreeMap<Id, &'s str> {
    let mut found = BTreeMap::new();
    let mut named = None;
    for (id, method) in tree::methods(file) {
        let is_serializing = matches!(
            method.name,
            "readObject" | "readObjectNoData" | "writeObject" | "readResolve" | "writeReplace"
        );
        if method.constructor
            || is_serializing
            || tree::visibility(file, id) != Visibility::Private
            || USED_BY_CONTAINERS
                .iter()
                .any(|name| file.types().annotation(method.modifiers, name).is_some())
        {
            continue;
        }
        if method.params.is_empty() {
            let named = named.get_or_insert_with(|| {
                named_by_annotations(file, "org.junit.jupiter.params.provider.MethodSource")
            });
            let name = method.name;
            let binary = binary_name(file, id).unwrap_or_default();
            let is_named = [name.to_owned(), format!("{binary}#{name}")]
                .iter()
                .any(|name| named.contains(name) || named.contains(&format!("{name}()")));
            if is_named {
                continue;
            }
        }
        _ = found.insert(id, method.name);
    }
    found
}

fn enclosing_method(file: &File<'_>, node: Id) -> Option<Id> {
    file.ancestors(node)
        .find(|above| tree::method(file, *above).is_some_and(|method| !method.constructor))
}

fn may_be_own(file: &File<'_>, usage: Id) -> bool {
    let types = file.types();
    let Some(searched) = types.searched_type(usage) else {
        return true;
    };
    if searched == Ty::UNKNOWN || searched == Ty::ERROR {
        return true;
    }
    let own = tree::enclosing_class(file, usage).and_then(|class| types.declared_class(class));
    own.is_some_and(|own| types.is_same(searched, types.declared_type(own)))
}

pub(super) fn private_methods(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut unused = candidates(file);
    if unused.is_empty() {
        return;
    }
    let names: HashSet<&str> = unused.values().copied().collect();
    let types = file.types();
    for (id, node) in file.nodes() {
        let name = match &node.data {
            Data::MethodInvocation { .. } => tree::called(file, id).map(|(_, name, _)| name),
            Data::MemberReference {
                name,
                is_new: false,
                ..
            } => Some(*name),
            _ => None,
        };
        let Some(name) = name.filter(|name| names.contains(name)) else {
            continue;
        };
        let call = types.call(id);
        if call.is_failed || call.sig.sym == MethodId::UNRESOLVED {
            if may_be_own(file, id) {
                unused.retain(|_, candidate| *candidate != name);
            }
            continue;
        }
        if let Some(called) = types.method(call.sig.sym).declaration
            && enclosing_method(file, id) != Some(called)
        {
            _ = unused.remove(&called);
        }
    }
    for (id, _) in unused {
        if let Some(method) = tree::method(file, id) {
            let signature = tree::signature(file, method);
            let message = format!("Avoid unused private methods such as '{signature}'.");
            report(file, found, METHOD, tree::name_span(file, id), message);
        }
    }
}
