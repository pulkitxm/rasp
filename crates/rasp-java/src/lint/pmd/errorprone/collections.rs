use crate::ast::Id;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation};

const MISMATCH: Kind = ("CollectionTypeMismatch", 3);

const COLLECTION: &str = "java.util.Collection";
const MAP: &str = "java.util.Map";

const ELEMENT: [&str; 6] = [
    "java.util.Collection#contains(java.lang.Object)",
    "java.util.Collection#remove(java.lang.Object)",
    "java.util.List#indexOf(java.lang.Object)",
    "java.util.List#lastIndexOf(java.lang.Object)",
    "java.util.Deque#removeFirstOccurrence(java.lang.Object)",
    "java.util.Deque#removeLastOccurrence(java.lang.Object)",
];
const ELEMENTS: [&str; 3] = [
    "java.util.Collection#removeAll(java.util.Collection)",
    "java.util.Collection#retainAll(java.util.Collection)",
    "java.util.Collection#containsAll(java.util.Collection)",
];
const KEY: [&str; 4] = [
    "java.util.Map#containsKey(java.lang.Object)",
    "java.util.Map#get(java.lang.Object)",
    "java.util.Map#getOrDefault(java.lang.Object,_)",
    "java.util.Map#remove(java.lang.Object)",
];
const VALUE: [&str; 3] = [
    "java.util.Map#containsValue(java.lang.Object)",
    "java.util.Hashtable#contains(java.lang.Object)",
    "java.util.concurrent.ConcurrentHashMap#contains(java.lang.Object)",
];
const ENTRY: [&str; 1] = ["java.util.Map#remove(java.lang.Object,java.lang.Object)"];

pub(super) fn type_mismatch(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((Some(target), name, [first, more @ ..])) = tree::called(file, id) else {
            continue;
        };
        let calls = |signatures: &[&str]| {
            signatures.iter().any(|signature| {
                let named = signature
                    .split_once('#')
                    .and_then(|(_, rest)| rest.split_once('('))
                    .is_some_and(|(wanted, _)| wanted == name);
                named && types.matches(id, signature)
            })
        };
        let owner = || Some(types.type_of(target)).filter(|ty| types.class_of(*ty).is_some());
        let mismatch = |ty: Ty, expected: Ty| (!fits(file, ty, expected)).then_some((ty, expected));
        let wrong = if calls(&ELEMENT) {
            owner()
                .and_then(|owner| parameter(file, owner, COLLECTION, 0))
                .and_then(|expected| mismatch(types.type_of(*first), expected))
        } else if calls(&ELEMENTS) {
            owner()
                .and_then(|owner| parameter(file, owner, COLLECTION, 0))
                .and_then(|expected| {
                    let ty = types.type_of(*first);
                    let is_collection =
                        types.class_of(ty).is_some() && types.is_subtype_of(ty, COLLECTION);
                    let ty = is_collection.then(|| parameter(file, ty, COLLECTION, 0))??;
                    mismatch(ty, expected)
                })
        } else if calls(&KEY) {
            owner()
                .and_then(|owner| parameter(file, owner, MAP, 0))
                .and_then(|expected| mismatch(types.type_of(*first), expected))
        } else if calls(&VALUE) {
            owner()
                .and_then(|owner| parameter(file, owner, MAP, 1))
                .and_then(|expected| mismatch(types.type_of(*first), expected))
        } else if calls(&ENTRY) {
            owner().and_then(|owner| {
                let key = parameter(file, owner, MAP, 0)?;
                let value = parameter(file, owner, MAP, 1)?;
                let second: Id = *more.first()?;
                mismatch(types.type_of(*first), key)
                    .or_else(|| mismatch(types.type_of(second), value))
            })
        } else {
            None
        };
        if let Some((ty, expected)) = wrong {
            let message = format!(
                "Object of type '{}' cannot be in collection expecting '{}'",
                types.print(ty),
                types.print(expected)
            );
            report(file, found, MISMATCH, tree::location(file, id), message);
        }
    }
}

fn parameter(file: &File<'_>, owner: Ty, class: &str, at: usize) -> Option<Ty> {
    let types = file.types();
    let above = types.as_super(owner, class)?;
    let argument = types.arguments(above).get(at).copied()?;
    Some(types.expected_by(argument))
}

fn fits(file: &File<'_>, ty: Ty, expected: Ty) -> bool {
    let types = file.types();
    if types.is_unresolved(ty) || types.is_wildcard(ty) {
        return true;
    }
    let raw = |ty: Ty| {
        if types.class_of(ty).is_some() {
            types.erasure(ty)
        } else {
            ty
        }
    };
    let (own, wanted) = (raw(ty), raw(expected));
    types.converts(own, wanted)
        || types.converts(wanted, own)
        || ty.is_primitive() && types.converts(ty.boxed(), expected)
}
