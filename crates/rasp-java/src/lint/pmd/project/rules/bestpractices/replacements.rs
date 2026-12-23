use crate::ast::{Class, Data, Id};
use crate::lint::pmd::expressions::{constructor_call, declared_type};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::access;
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation, tree};

use super::nodes::class_types;

const ENUMERATION: Kind = ("ReplaceEnumerationWithIterator", 3);
const HASHTABLE: Kind = ("ReplaceHashtableWithMap", 3);
const VECTOR: Kind = ("ReplaceJavaUtilVector", 3);
const ENUM: Kind = ("UseEnumCollections", 3);

pub(super) fn enumerations(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, class) in tree::classes(file) {
        for ty in implemented(class) {
            if is_exactly(file, *ty, "java.util.Enumeration") {
                let message =
                    "Consider replacing this Enumeration with the newer java.util.Iterator";
                report(file, found, ENUMERATION, tree::span(file, *ty), message);
            }
        }
    }
}

fn implemented<'c>(class: &'c Class<'_>) -> &'c [Id] {
    if tree::is_interface(class) {
        &[]
    } else {
        &class.implements
    }
}

pub(super) fn hashtables(file: &File<'_>, found: &mut Vec<Violation>) {
    for id in class_types(file) {
        if is_exactly(file, id, "java.util.Hashtable") {
            let message = "Consider replacing this Hashtable with the newer java.util.Map";
            report(file, found, HASHTABLE, tree::span(file, id), message);
        }
    }
}

pub(super) fn vectors(file: &File<'_>, found: &mut Vec<Violation>) {
    for id in class_types(file) {
        if is_vector(file, id) && !is_declared(file, id) {
            let message = "Consider replacing java.util.Vector with java.util.ArrayList or java.util.ArrayDeque";
            report(file, found, VECTOR, tree::span(file, id), message);
        }
    }
}

fn is_vector(file: &File<'_>, ty: Id) -> bool {
    file.types().is_a(ty, "java.util.Vector")
}

fn is_declared(file: &File<'_>, ty: Id) -> bool {
    let Some(call) = file.parent(ty) else {
        return false;
    };
    let is_created = constructor_call(file, call).is_some_and(|(created, _)| created == ty);
    let declared = tree::parent(file, call).filter(|_| is_created);
    declared
        .and_then(|variable| declared_type(file, variable))
        .is_some_and(|ty| !matches!(file.data(ty), Data::ArrayType { .. }) && is_vector(file, ty))
}

pub(super) fn enum_collections(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((created, _)) = constructor_call(file, id) else {
            continue;
        };
        let ty = types.type_of(id);
        let better = if types.is_exactly(ty, "java.util.HashMap") {
            "EnumMap"
        } else if types.is_exactly(ty, "java.util.HashSet") {
            "EnumSet"
        } else {
            continue;
        };
        let key = types.arguments(ty).first().copied();
        let class = key.and_then(|key| types.class_of(key));
        if class.is_some_and(|class| types.class(class).flags & access::ENUM != 0) {
            let message = format!("This collection could be an {better}");
            report(file, found, ENUM, tree::span(file, created), message);
        }
    }
}
