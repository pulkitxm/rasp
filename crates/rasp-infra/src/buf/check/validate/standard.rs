/*!
Derived from protovalidate, changed and rewritten in Rust.
Copyright 2023-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::names;
use crate::buf::cel::{Initial, Kind, Provider, Type};

const RULES: &str = include_str!("standard.txt");
const MASK: &str = "google.protobuf.FieldMask";
pub(super) const UINT: &[&str] = &[
    "len",
    "min_len",
    "max_len",
    "len_bytes",
    "min_bytes",
    "max_bytes",
];

#[derive(Debug, Clone, Copy)]
pub(super) struct Standard {
    pub(super) number: i32,
    pub(super) name: &'static str,
    pub(super) message: &'static str,
    pub(super) expression: &'static str,
}

fn group(kind: &str) -> &str {
    match kind {
        "double" => "float",
        "float" | "bool" | "string" | "bytes" | "enum" | "duration" | "field_mask"
        | "timestamp" => kind,
        "any" | "repeated" | "map" => "",
        _ => "number",
    }
}

pub(super) fn standard(kind: &str) -> impl Iterator<Item = Standard> {
    let group = group(kind);
    RULES.lines().filter_map(move |line| {
        let mut parts = line.split('\t');
        if parts.next()? != group {
            return None;
        }
        Some(Standard {
            number: parts.next()?.parse().ok()?,
            name: parts.next()?,
            message: parts.next()?,
            expression: parts.next()?,
        })
    })
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Pinned {
    pub(super) kind: &'static str,
    pub(super) native: bool,
}

impl Provider for Pinned {
    fn has_message(&self, name: &str) -> bool {
        name == MASK || names::rules_name(self.kind).is_some_and(|rules| rules == name)
    }

    fn field(&self, message: &str, name: &str) -> Option<Type> {
        let string = || Type::simple(Kind::String);
        if message == MASK {
            return (name == "paths").then(|| Type::list(string()));
        }
        names::number(self.kind, name)?;
        let subject = names::subject_of(message)?;
        Some(match name {
            "in" | "not_in" if self.kind == "field_mask" => Type::list(string()),
            "in" | "not_in" | "example" => Type::list(subject),
            "pattern" => string(),
            "within" => Type::simple(Kind::Duration),
            "well_known_regex" => Type::simple(Kind::Int),
            "const" | "lt" | "lte" | "gt" | "gte" | "prefix" | "suffix" | "contains"
            | "not_contains" => subject,
            name if UINT.contains(&name) => Type::simple(Kind::Uint),
            _ => Type::simple(Kind::Bool),
        })
    }

    fn enum_value(&self, _name: &str) -> Option<i64> {
        None
    }

    fn initial(&self, _message: &str, _name: &str) -> Initial {
        Initial::Zero
    }
}
