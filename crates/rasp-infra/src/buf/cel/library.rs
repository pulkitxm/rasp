/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::catalog::Catalog;
use super::signatures::FUNCTIONS;
use super::types::{Kind, Type};

#[derive(Debug, Clone)]
pub(super) struct Overload {
    pub(super) member: bool,
    pub(super) args: Vec<Type>,
    pub(super) result: Type,
    pub(super) params: Vec<&'static str>,
}

#[derive(Debug)]
pub(super) struct Library {
    functions: HashMap<&'static str, Vec<Overload>>,
}

fn split(text: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    let parts = text.split(|found| {
        match found {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        found == ',' && depth == 0
    });
    parts.map(str::trim).collect()
}

fn read(text: &str) -> Type {
    let inner = |name: &str| {
        let rest = text
            .strip_prefix(name)?
            .strip_prefix('(')?
            .strip_suffix(')')?;
        Some(split(rest).into_iter().map(read).collect::<Vec<_>>())
    };
    if let Some(ty) = Type::named(text) {
        return ty;
    }
    let mut lists = inner("list").unwrap_or_default().into_iter();
    if let Some(item) = lists.next() {
        return Type::list(item);
    }
    let mut maps = inner("map").unwrap_or_default().into_iter();
    if let (Some(key), Some(value)) = (maps.next(), maps.next()) {
        return Type::map(key, value);
    }
    match inner("type").unwrap_or_default().into_iter().next() {
        Some(inner) => Type::type_of(inner),
        None => Type::param(text),
    }
}

fn overload(text: &'static str) -> Option<Overload> {
    let member = text.strip_prefix('.');
    let (args, result) = member.unwrap_or(text).split_once(" -> ")?;
    let params = ["A", "B"]
        .into_iter()
        .filter(|name| text.contains(name))
        .collect();
    let args = split(args).into_iter().map(read).collect();
    Some(Overload {
        member: member.is_some(),
        args,
        result: read(result),
        params,
    })
}

impl Default for Library {
    fn default() -> Self {
        let functions = FUNCTIONS.iter().map(|(name, overloads)| {
            (
                *name,
                overloads.iter().filter_map(|text| overload(text)).collect(),
            )
        });
        Self {
            functions: functions.collect(),
        }
    }
}

impl Library {
    pub(super) fn find(&self, name: &str) -> Option<&[Overload]> {
        let name = name.strip_prefix('.').unwrap_or(name);
        self.functions.get(name).map(Vec::as_slice)
    }

    pub(super) fn catalog(&self, variables: &[(&str, Type)]) -> Catalog {
        let functions = self.functions.keys().copied();
        Catalog::new(functions.chain(variables.iter().map(|variable| variable.0)))
    }
}

pub(super) fn standard_type(name: &str) -> Option<Type> {
    Some(match name {
        "bool" | "bytes" | "double" | "int" | "string" | "type" | "uint" => Type::named(name)?,
        "null_type" => Type::simple(Kind::Null),
        "google.protobuf.Duration" => Type::simple(Kind::Duration),
        "google.protobuf.Timestamp" => Type::simple(Kind::Timestamp),
        "list" => Type::list(Type::simple(Kind::Dyn)),
        "map" => Type::map(Type::simple(Kind::Dyn), Type::simple(Kind::Dyn)),
        _ => return None,
    })
}
