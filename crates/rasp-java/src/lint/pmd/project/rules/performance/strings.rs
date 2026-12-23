use super::support::{STRING, is_concatenation, is_string, receiver, string_literal, whole_number};
use crate::ast::{BinaryOp, Data, Flags, Id, LiteralKind};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::typing::is_exactly;
use crate::lint::pmd::{File, Violation, tree};

const BLANK: Kind = ("InefficientEmptyStringCheck", 3);
const CONVERTED: Kind = ("StringToString", 3);
const CREATED: Kind = ("StringInstantiation", 2);
const EMPTY: Kind = ("AddEmptyString", 3);
const FORMATTED: Kind = ("UselessStringValueOf", 3);
const SEARCHED: Kind = ("UseIndexOfChar", 3);

pub(super) fn created(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((ty, args @ ([] | [_]))) = constructor_call(file, id) else {
            continue;
        };
        if !is_exactly(file, ty, STRING) {
            continue;
        }
        let is_decoded = args.iter().any(|arg| {
            let ty = types.type_of(tree::strip(file, *arg));
            types.is_exactly(ty, "byte[]")
                || types.is_exactly(ty, "char[]")
                || types.is_unresolved(ty)
        });
        if !is_decoded {
            let message = "Avoid instantiating String objects; this is usually unnecessary.";
            report(file, found, CREATED, tree::location(file, id), message);
        }
    }
}

pub(super) fn converted(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if matches!(tree::called(file, id), Some((_, "toString", [])))
            && file.types().matches(id, "java.lang.String#toString()")
        {
            let message = "Avoid calling toString() on String objects; this is unnecessary.";
            report(file, found, CONVERTED, tree::location(file, id), message);
        }
    }
}

fn formatted_value(file: &File<'_>, call: Id) -> Option<Id> {
    let (_, "valueOf", [value]) = tree::called(file, call)? else {
        return None;
    };
    let types = file.types();
    types
        .is_exactly(types.call(call).sig.owner, STRING)
        .then(|| tree::strip(file, *value))
}

pub(super) fn formatted(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some(value) = formatted_value(file, id) else {
            continue;
        };
        let Some(sum) = tree::parent(file, id).filter(|above| is_concatenation(file, *above))
        else {
            continue;
        };
        let Data::Binary { left, right, .. } = file.data(sum) else {
            continue;
        };
        let (left, right) = (tree::strip(file, *left), tree::strip(file, *right));
        let other = if left == id { right } else { left };
        let is_useless = is_exactly(file, value, STRING)
            || is_exactly(file, other, STRING)
                && types.component(types.type_of(value)).is_none()
                && (right == id || formatted_value(file, other).is_none());
        if is_useless {
            let message = "No need to call String.valueOf to append to a string.";
            report(file, found, FORMATTED, tree::location(file, id), message);
        }
    }
}

pub(super) fn searches(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((Some(target), "indexOf" | "lastIndexOf", [text, ..])) = tree::called(file, id)
        else {
            continue;
        };
        if string_literal(file, tree::strip(file, *text)) == Some(1)
            && is_string(file, tree::strip(file, target))
        {
            let message = "String.indexOf(char) is faster than String.indexOf(String).";
            report(file, found, SEARCHED, tree::location(file, id), message);
        }
    }
}

pub(super) fn blank_checks(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((Some(target), name, [])) = tree::called(file, id) else {
            continue;
        };
        let is_check = match name {
            "length" => is_compared_to_zero(file, id),
            "isEmpty" | "isBlank" => true,
            _ => false,
        };
        if !is_check {
            continue;
        }
        let target = tree::strip(file, target);
        let is_trimmed = matches!(
            tree::called(file, target),
            Some((Some(_), "trim" | "strip", []))
        );
        if is_trimmed && receiver(file, target).is_some_and(|text| is_string(file, text)) {
            let message = "String.trim().length() == 0 / String.trim().isEmpty() is an inefficient way to validate a blank String.";
            report(file, found, BLANK, tree::location(file, id), message);
        }
    }
}

fn is_compared_to_zero(file: &File<'_>, id: Id) -> bool {
    let Some(Data::Binary { op, left, right }) = tree::parent_data(file, id) else {
        return false;
    };
    let is_left = tree::strip(file, *left) == id;
    let wanted = match op {
        BinaryOp::Equal | BinaryOp::NotEqual => 0,
        BinaryOp::Less | BinaryOp::GreaterEqual => i32::from(is_left),
        BinaryOp::Greater | BinaryOp::LessEqual => i32::from(!is_left),
        _ => return false,
    };
    whole_number(file, if is_left { *right } else { *left }) == Some(wanted)
}

pub(super) fn empty(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let is_empty = match node.data {
            Data::Literal {
                kind: LiteralKind::String,
            } => node.end - node.start == 2,
            Data::Literal {
                kind: LiteralKind::TextBlock,
            } => string_literal(file, id) == Some(0),
            _ => false,
        };
        if !is_empty {
            continue;
        }
        added(file, id, found);
        let Some(variable) = tree::parent(file, id) else {
            continue;
        };
        if tree::variable(file, variable).is_some()
            && tree::effective(file, variable).contains(Flags::FINAL)
        {
            for usage in file.types().usages(variable).iter() {
                added(file, *usage, found);
            }
        }
    }
}

fn added(file: &File<'_>, id: Id, found: &mut Vec<Violation>) {
    let Some(above) = tree::parent(file, id) else {
        return;
    };
    let is_sum = matches!(
        file.data(above),
        Data::Binary {
            op: BinaryOp::Plus,
            ..
        }
    );
    let is_annotation = |id: Id| matches!(file.data(id), Data::Annotation { .. });
    if is_sum && !file.ancestors(above).any(is_annotation) {
        let message = "Do not add empty strings";
        report(file, found, EMPTY, tree::location(file, id), message);
    }
}
