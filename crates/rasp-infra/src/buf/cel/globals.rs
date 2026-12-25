/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::types::Type;

const TABLE: &str = include_str!("globals.txt");
const PACKAGE: &str = "google.protobuf.";

fn row(name: &str) -> Option<&'static str> {
    let name = name.strip_prefix(PACKAGE)?;
    TABLE.lines().find_map(|line| {
        let rest = line.strip_prefix(name)?;
        (rest.is_empty() || rest.starts_with(' ')).then_some(rest)
    })
}

fn read(text: &str) -> Type {
    let inner = |name: &str| text.strip_prefix(name)?.strip_suffix(')');
    if let Some(item) = inner("list(") {
        return Type::list(read(item));
    }
    if let Some((key, value)) = inner("map(").and_then(|pair| pair.split_once(',')) {
        return Type::map(read(key), read(value));
    }
    Type::named(text).unwrap_or_else(|| Type::object(text))
}

pub(in super::super) fn has_message(name: &str) -> bool {
    row(name).is_some_and(|row| !row.contains('='))
}

pub(in super::super) fn field(message: &str, name: &str) -> Option<Type> {
    let mut fields = row(message)?
        .split(' ')
        .filter_map(|field| field.split_once(':'));
    fields
        .find(|field| field.0 == name)
        .map(|field| read(field.1))
}

pub(in super::super) fn enum_value(name: &str) -> Option<i64> {
    let (parent, name) = name.rsplit_once('.')?;
    let mut values = row(parent)?
        .split(' ')
        .filter_map(|value| value.split_once('='));
    values.find(|value| value.0 == name)?.1.parse().ok()
}
