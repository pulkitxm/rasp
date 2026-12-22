use super::File;
use super::tree::{self, Visibility};
use super::types::ClassId;
use super::typing::is_annotated;
use crate::ast::{Class, Data, Flags, Id, Method};
use std::collections::{BTreeMap, BTreeSet};

const CASE: &str = "junit.framework.TestCase";
const JUNIT4: &[&str] = &["org.junit.Test"];
const JUPITER: &[&str] = &[
    "org.junit.jupiter.api.Test",
    "org.junit.jupiter.api.RepeatedTest",
    "org.junit.jupiter.api.TestFactory",
    "org.junit.jupiter.api.TestTemplate",
    "org.junit.jupiter.params.ParameterizedTest",
];
const NESTED: &[&str] = &["org.junit.jupiter.api.Nested"];
const TESTNG: &[&str] = &["org.testng.annotations.Test"];

pub fn is_junit4_method(file: &File<'_>, id: Id) -> bool {
    is_annotated(file, id, JUNIT4)
}

pub fn is_jupiter_method(file: &File<'_>, id: Id) -> bool {
    is_annotated(file, id, JUPITER)
}

pub fn is_junit3_method(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    method.name.starts_with("test")
        && is_void(file, method)
        && tree::visibility(file, id) == Visibility::Public
        && file.parent(id).is_some_and(|owner| {
            tree::class(file, owner).is_some_and(|class| is_junit3(file, owner, class))
        })
}

fn is_junit3(file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
    tree::is_regular_class(class)
        && !tree::is_nested(file, id)
        && !tree::explicit(file, id, Flags::ABSTRACT)
        && class.extends.is_some_and(|ty| file.types().is_a(ty, CASE))
}

pub fn is_test_class(
    file: &File<'_>,
    nodes: &BTreeMap<ClassId, Id>,
    id: Id,
    class: &Class<'_>,
) -> bool {
    if is_junit3(file, id, class) {
        return true;
    }
    let is_free = tree::enclosing_class(file, id).is_none()
        || tree::effective(file, id).contains(Flags::STATIC);
    is_free
        && tree::is_regular_class(class)
        && !tree::explicit(file, id, Flags::ABSTRACT)
        && lineage(file, nodes, id).into_iter().any(|class| {
            class.members.iter().any(|member| match file.data(*member) {
                Data::Method(method) => {
                    !method.constructor
                        && [JUNIT4, JUPITER, TESTNG]
                            .iter()
                            .any(|names| is_annotated(file, *member, names))
                }
                Data::Class(_) => is_annotated(file, *member, NESTED),
                _ => false,
            })
        })
}

fn lineage<'f, 's>(
    file: &'f File<'s>,
    nodes: &BTreeMap<ClassId, Id>,
    id: Id,
) -> Vec<&'f Class<'s>> {
    let types = file.types();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    let mut pending = vec![id];
    while let Some(id) = pending.pop() {
        if let Some(class) = tree::class(file, id).filter(|_| seen.insert(id)) {
            found.push(class);
            let above = class.extends.iter().chain(&class.implements);
            pending.extend(above.filter_map(|ty| {
                let class = types.class_of(types.type_of(*ty))?;
                nodes.get(&class).copied()
            }));
        }
    }
    found
}

pub fn is_in_junit3_class(file: &File<'_>, member: Id) -> bool {
    tree::enclosing_class(file, member).is_some_and(|owner| {
        tree::class(file, owner).is_some_and(|class| is_junit3(file, owner, class))
    })
}

pub fn is_test_method(file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
    let is_junit = || {
        !tree::explicit(file, id, Flags::STATIC)
            && method.body.is_some()
            && (is_jupiter_method(file, id)
                || is_junit4_method(file, id)
                || is_junit3_method(file, id, method))
    };
    is_annotated(file, id, TESTNG) || is_junit()
}

pub fn is_void(file: &File<'_>, method: &Method<'_>) -> bool {
    method
        .return_type
        .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "void" }))
}
