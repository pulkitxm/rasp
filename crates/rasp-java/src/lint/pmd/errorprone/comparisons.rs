use super::settings::list;
use crate::ast::{BinaryOp, Data, Id, LiteralKind};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::{
    accessed, equality, is_null, is_operand, variable_access, within,
};
use crate::lint::pmd::paths::Path;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation};
use std::collections::BTreeMap;

const BROKEN: Kind = ("BrokenNullCheck", 2);
const NAN: Kind = ("ComparisonWithNaN", 3);
const REFERENCES: Kind = ("CompareObjectsWithEquals", 3);
const STRINGS: Kind = ("UseEqualsToCompareStrings", 3);
const UNUSED_CHECK: Kind = ("UnusedNullCheckInEquals", 3);

const BY_REFERENCE: [&str; 2] = ["java.lang.Enum", "java.lang.Class"];

pub(super) fn references(file: &File<'_>, found: &mut Vec<Violation>) {
    compared(file, &BY_REFERENCE, true, found);
}

pub(crate) fn objects(options: &mut Options<'_>) -> Check {
    let names = list(
        options,
        "typesThatCompareByReference",
        "java.lang.Enum,java.lang.Class",
    );
    Box::new(move |file, found| {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        compared(file, &names, false, found);
    })
}

fn compared(file: &File<'_>, by_reference: &[&str], has_strings: bool, found: &mut Vec<Violation>) {
    let types = file.types();
    let is_method =
        |_: Id, data: &Data<'_>| matches!(data, Data::Method(method) if !method.constructor);
    let mut nearest = None;
    for (id, node) in file.nodes() {
        if !matches!(node.data, Data::Binary { .. }) {
            continue;
        }
        let Some((_, left, right)) = equality(file, id) else {
            continue;
        };
        let sides = [left, right];
        if sides.iter().any(|side| is_null(file, *side)) {
            continue;
        }
        let kinds = sides.map(|side| types.type_of(side));
        if kinds.iter().any(|ty| ty.is_primitive()) {
            continue;
        }
        let span = tree::location(file, id);
        if has_strings
            && kinds
                .iter()
                .all(|ty| types.is_exactly(*ty, "java.lang.String"))
        {
            let message = "Use equals() to compare strings instead of '==' or '!='";
            report(file, found, STRINGS, span, message);
        }
        let is_compared = |ty: &Ty| {
            types.is_subtype_of(*ty, "java.lang.Object")
                && !by_reference
                    .iter()
                    .any(|name| types.is_declared_a(*ty, name))
        };
        let is_constant =
            |side: &Id| accessed(file, *side).is_some_and(|name| name.to_uppercase() == name);
        if !kinds.iter().all(is_compared) || sides.iter().any(is_constant) {
            continue;
        }
        let nearest = nearest.get_or_insert_with(|| tree::nearest(file, is_method));
        let in_equals = tree::lookup(nearest, id)
            .and_then(|method| tree::method(file, method))
            .is_some_and(|method| method.name == "equals");
        if !in_equals {
            let message = "Use equals() to compare object references.";
            report(file, found, REFERENCES, span, message);
        }
    }
}

pub(super) fn not_a_number(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if !matches!(node.data, Data::MemberSelect { name: "NaN", .. }) {
            continue;
        }
        let is_compared = matches!(
            tree::parent_data(file, id),
            Some(Data::Binary {
                op: BinaryOp::Equal
                    | BinaryOp::NotEqual
                    | BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual,
                ..
            })
        );
        if is_compared
            && accessed(file, id).is_some()
            && matches!(file.types().type_of(id), Ty::DOUBLE | Ty::FLOAT)
        {
            let message = "Comparisons with NaN always return false";
            report(file, found, NAN, tree::location(file, id), message);
        }
    }
}

pub(super) fn unused_null_check(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    let mut checked: Option<BTreeMap<&str, Vec<u32>>> = None;
    for (id, _) in file.nodes() {
        let Some((target, "equals", [arg])) = tree::called(file, id) else {
            continue;
        };
        let Some(above) = tree::parent(file, id) else {
            continue;
        };
        if !matches!(
            file.data(above),
            Data::Binary {
                op: BinaryOp::And,
                ..
            }
        ) {
            continue;
        }
        let Some(name) = variable_access(file, tree::strip(file, *arg)) else {
            continue;
        };
        let checked = checked.get_or_insert_with(|| not_null(file));
        let (start, end) = tree::span(file, above);
        let is_checked = checked.get(name).is_some_and(|places| {
            let first = places.partition_point(|at| *at < start);
            places.get(first).is_some_and(|at| *at < end)
        });
        let is_fixed = target.is_some_and(|target| {
            let target = tree::strip(file, target);
            tree::is_literal(file, target, LiteralKind::String)
                || tree::is_literal(file, target, LiteralKind::TextBlock)
                || variable_access(file, target).is_some()
                    && types
                        .constant(target)
                        .is_some_and(|folded| folded.is_constant)
        });
        if is_checked && !is_fixed && types.matches(id, "java.lang.Object#equals(java.lang.Object)")
        {
            let message = "Invoke equals() on the object you've already ensured is not null";
            report(file, found, UNUSED_CHECK, tree::location(file, id), message);
        }
    }
}

fn not_null<'s>(file: &File<'s>) -> BTreeMap<&'s str, Vec<u32>> {
    let mut checked: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for (id, node) in file.nodes() {
        if !matches!(node.data, Data::Binary { .. }) {
            continue;
        }
        if let Some((BinaryOp::NotEqual, left, right)) = equality(file, id)
            && (is_null(file, left) || is_null(file, right))
        {
            let names = [left, right].map(|side| variable_access(file, side));
            for name in names.into_iter().flatten() {
                checked.entry(name).or_default().push(node.start);
            }
        }
    }
    checked
        .values_mut()
        .for_each(|places| places.sort_unstable());
    checked
}

pub(super) fn broken_null_check(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Binary { op, left, right } = &node.data else {
            continue;
        };
        let Some((checked, one, other)) = equality(file, *left) else {
            continue;
        };
        let is_guard = matches!(
            (checked, op),
            (BinaryOp::NotEqual, BinaryOp::And) | (BinaryOp::Equal, BinaryOp::Or)
        );
        if is_guard {
            continue;
        }
        let tested = if is_null(file, one) {
            other
        } else if is_null(file, other) {
            one
        } else {
            continue;
        };
        let Some(path) = Path::of(file, tested) else {
            continue;
        };
        for id in within(file, *right) {
            if !is_operand(file, id) {
                continue;
            }
            let is_dereferenced =
                qualifier(file, id).is_some_and(|qualifier| path.matches(file, qualifier));
            let message = if is_dereferenced {
                "Dereferencing the qualifier of this expression will throw a NullPointerException"
            } else if is_unboxed(file, id) && path.matches(file, id) {
                "Unboxing this operand will throw a NullPointerException"
            } else {
                continue;
            };
            report(file, found, BROKEN, tree::location(file, id), message);
        }
    }
}

fn qualifier(file: &File<'_>, id: Id) -> Option<Id> {
    match file.data(id) {
        Data::MemberSelect { expr, .. } => accessed(file, id).map(|_| *expr),
        Data::MethodInvocation { .. } => tree::called(file, id)?.0,
        Data::NewClass { enclosing, .. } => *enclosing,
        Data::ArrayAccess { expr, .. } | Data::MemberReference { expr, .. } => Some(*expr),
        _ => None,
    }
}

fn is_unboxed(file: &File<'_>, id: Id) -> bool {
    let Some(Data::Binary { op, left, right }) = tree::parent_data(file, id) else {
        return false;
    };
    let types = file.types();
    let is_primitive = |id: Id| types.type_of(id).is_primitive();
    is_primitive(*left) != is_primitive(*right)
        || !matches!(op, BinaryOp::Equal | BinaryOp::NotEqual)
}
