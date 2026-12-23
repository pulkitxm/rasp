use std::collections::BTreeMap;
use std::fmt;

use crate::limit;
use crate::tflint::value::{Field, Type, Value, convert, type_of};

const MAX_SHOWN: usize = 60;

struct Shown<'t>(&'t Type);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Type::Any => formatter.write_str("any"),
            Type::Bool => formatter.write_str("bool"),
            Type::Number => formatter.write_str("number"),
            Type::Text => formatter.write_str("string"),
            Type::List(inner) => write!(formatter, "list({})", Shown(inner)),
            Type::Set(inner) => write!(formatter, "set({})", Shown(inner)),
            Type::Map(inner) => write!(formatter, "map({})", Shown(inner)),
            Type::Object(_) => formatter.write_str("object"),
            Type::Tuple(_) => formatter.write_str("tuple"),
        }
    }
}

const fn noun(kind: &Type) -> &'static str {
    match kind {
        Type::Any => "another value",
        Type::Bool => "a bool",
        Type::Number => "a number",
        Type::Text => "a string",
        Type::List(_) | Type::Tuple(_) => "a list",
        Type::Set(_) => "a set",
        Type::Map(_) => "a map",
        Type::Object(_) => "an object",
    }
}

enum Parts<'v> {
    Named(Vec<(&'v str, Value)>),
    Listed(Vec<Value>),
    Every(Value),
    Whole,
}

fn parts(value: &Value) -> Parts<'_> {
    let unknown = |kind: &Type| Value::Unknown(kind.clone());
    match value {
        Value::Object(items) => Parts::Named(
            items
                .iter()
                .map(|(name, item)| (name.as_str(), item.clone()))
                .collect(),
        ),
        Value::Unknown(Type::Object(fields)) => Parts::Named(
            fields
                .iter()
                .map(|(name, field)| (name.as_str(), unknown(&field.kind)))
                .collect(),
        ),
        Value::List(items) => Parts::Listed(items.to_vec()),
        Value::Unknown(Type::Tuple(kinds)) => Parts::Listed(kinds.iter().map(unknown).collect()),
        Value::Unknown(Type::List(inner) | Type::Set(inner) | Type::Map(inner)) => {
            Parts::Every(unknown(inner))
        }
        _ => Parts::Whole,
    }
}

fn wrong_field(
    items: &[(&str, Value)],
    fields: &BTreeMap<String, Field>,
    place: &str,
) -> Option<String> {
    fields.iter().find_map(|(name, field)| {
        let place = format!("{place}.{name}");
        let item = items
            .binary_search_by_key(&name.as_str(), |(known, _)| known)
            .ok()
            .and_then(|index| items.get(index));
        match item {
            Some((_, item)) => mismatch(item, &field.kind, &place),
            None if field.default.is_none() => Some(format!("the attribute `{place}` is missing")),
            None => None,
        }
    })
}

pub(super) fn mismatch(value: &Value, kind: &Type, place: &str) -> Option<String> {
    if limit::step() || convert(value, kind).is_ok() {
        return None;
    }
    let indexed = |index: usize| format!("{place}[{index}]");
    let found = match (parts(value), kind) {
        (Parts::Named(items), Type::Object(fields)) => wrong_field(&items, fields, place),
        (Parts::Named(items), Type::Map(inner)) => items
            .iter()
            .find_map(|(name, item)| mismatch(item, inner, &format!("{place}[\"{name}\"]"))),
        (Parts::Listed(items), Type::List(inner) | Type::Set(inner)) => items
            .iter()
            .enumerate()
            .find_map(|(index, item)| mismatch(item, inner, &indexed(index))),
        (Parts::Listed(items), Type::Tuple(kinds)) if items.len() == kinds.len() => items
            .iter()
            .zip(kinds)
            .enumerate()
            .find_map(|(index, (item, kind))| mismatch(item, kind, &indexed(index))),
        (Parts::Every(item), Type::List(inner) | Type::Set(inner))
            if !matches!(value, Value::Unknown(Type::Map(_))) =>
        {
            mismatch(&item, inner, &format!("{place}[*]"))
        }
        (Parts::Every(item), Type::Map(inner)) if matches!(value, Value::Unknown(Type::Map(_))) => {
            mismatch(&item, inner, &format!("{place}[*]"))
        }
        _ => None,
    };
    let is_mixed = match kind {
        Type::List(inner) | Type::Set(inner) | Type::Map(inner) => {
            **inner == Type::Any && !matches!(parts(value), Parts::Whole)
        }
        _ => false,
    };
    if is_mixed {
        return found.or_else(|| Some(format!("the values in `{place}` have different types")));
    }
    found.or_else(|| {
        let shown: String = Shown(kind).to_string().chars().take(MAX_SHOWN).collect();
        Some(format!(
            "`{place}` must be `{shown}`, but this is {}",
            noun(&type_of(value))
        ))
    })
}
