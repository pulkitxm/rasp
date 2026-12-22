/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Kind {
    Dyn,
    Any,
    Bool,
    Bytes,
    Double,
    Duration,
    Error,
    Int,
    List,
    Map,
    Null,
    Function,
    String,
    Struct,
    Timestamp,
    Type,
    Param,
    Uint,
}

#[derive(Debug)]
struct Inner {
    kind: Kind,
    name: Arc<str>,
    params: Vec<Type>,
    nullable: bool,
    size: usize,
    depth: usize,
    is_cut: bool,
}

#[derive(Debug, Clone)]
pub(in super::super) struct Type(Arc<Inner>);

const MAX_SIZE: usize = 2_000;
const MAX_DEPTH: usize = 300;

const SIMPLE: &[(&str, Kind, &str)] = &[
    ("dyn", Kind::Dyn, "dyn"),
    ("any", Kind::Any, "google.protobuf.Any"),
    ("bool", Kind::Bool, "bool"),
    ("bytes", Kind::Bytes, "bytes"),
    ("double", Kind::Double, "double"),
    ("duration", Kind::Duration, "google.protobuf.Duration"),
    ("int", Kind::Int, "int"),
    ("null", Kind::Null, "null_type"),
    ("string", Kind::String, "string"),
    ("timestamp", Kind::Timestamp, "google.protobuf.Timestamp"),
    ("type", Kind::Type, "type"),
    ("uint", Kind::Uint, "uint"),
];

fn wrapped(name: &str) -> Option<Kind> {
    Some(match name.strip_prefix("google.protobuf.")? {
        "BoolValue" => Kind::Bool,
        "BytesValue" => Kind::Bytes,
        "DoubleValue" | "FloatValue" => Kind::Double,
        "Int64Value" | "Int32Value" => Kind::Int,
        "UInt64Value" | "UInt32Value" => Kind::Uint,
        "StringValue" => Kind::String,
        _ => return None,
    })
}

fn known(name: &str) -> Option<Type> {
    Some(match name.strip_prefix("google.protobuf.")? {
        "Any" => Type::simple(Kind::Any),
        "Duration" => Type::simple(Kind::Duration),
        "Timestamp" => Type::simple(Kind::Timestamp),
        "ListValue" => Type::list(Type::simple(Kind::Dyn)),
        "NullValue" => Type::simple(Kind::Null),
        "Struct" => Type::map(Type::simple(Kind::String), Type::simple(Kind::Dyn)),
        "Value" => Type::simple(Kind::Dyn),
        _ => return None,
    })
}

impl Type {
    fn new(kind: Kind, name: &str, params: Vec<Self>, nullable: bool) -> Self {
        let sizes = params.iter().map(|param| param.0.size);
        let size = 1 + sizes.sum::<usize>();
        let depth = params.iter().map(|param| param.0.depth).max();
        let depth = 1 + depth.unwrap_or_default();
        if size > MAX_SIZE || depth > MAX_DEPTH {
            return Self::cut();
        }
        Self(Arc::new(Inner {
            kind,
            name: name.into(),
            is_cut: params.iter().any(Self::is_cut),
            params,
            nullable,
            size,
            depth,
        }))
    }

    pub(super) fn cut() -> Self {
        Self(Arc::new(Inner {
            kind: Kind::Error,
            name: "error".into(),
            params: Vec::new(),
            nullable: false,
            size: 1,
            depth: 1,
            is_cut: true,
        }))
    }

    pub(super) fn is_cut(&self) -> bool {
        self.0.is_cut
    }

    pub(in super::super) fn simple(kind: Kind) -> Self {
        let found = SIMPLE.iter().find(|entry| entry.1 == kind);
        Self::new(
            kind,
            found.map_or("error", |entry| entry.2),
            Vec::new(),
            false,
        )
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        SIMPLE
            .iter()
            .find(|entry| entry.0 == name)
            .map(|entry| Self::simple(entry.1))
    }

    pub(in super::super) fn list(item: Self) -> Self {
        Self::new(Kind::List, "list", vec![item], false)
    }

    pub(in super::super) fn map(key: Self, value: Self) -> Self {
        Self::new(Kind::Map, "map", vec![key, value], false)
    }

    pub(super) fn param(name: &str) -> Self {
        Self::new(Kind::Param, name, Vec::new(), false)
    }

    pub(super) fn type_of(inner: Self) -> Self {
        Self::new(Kind::Type, "type", vec![inner], false)
    }

    pub(super) fn function(result: Self, args: &[Self]) -> Self {
        let params = std::iter::once(result)
            .chain(args.iter().cloned())
            .collect();
        Self::new(Kind::Function, "function", params, false)
    }

    pub(in super::super) fn object(name: &str) -> Self {
        if let Some(kind) = wrapped(name) {
            let plain = Self::simple(kind);
            return Self::new(kind, plain.name(), Vec::new(), true);
        }
        known(name).unwrap_or_else(|| Self::new(Kind::Struct, name, Vec::new(), false))
    }

    pub(in super::super) fn kind(&self) -> Kind {
        self.0.kind
    }

    pub(super) fn name(&self) -> &str {
        &self.0.name
    }

    pub(super) fn params(&self) -> &[Self] {
        &self.0.params
    }

    pub(super) fn first(&self) -> Self {
        self.0
            .params
            .first()
            .cloned()
            .unwrap_or_else(|| Self::simple(Kind::Dyn))
    }

    pub(super) fn second(&self) -> Self {
        self.0
            .params
            .get(1)
            .cloned()
            .unwrap_or_else(|| Self::simple(Kind::Dyn))
    }

    pub(super) fn with_params(&self, params: Vec<Self>) -> Self {
        Self::new(self.0.kind, &self.0.name, params, self.0.nullable)
    }

    pub(super) fn is_dyn(&self) -> bool {
        matches!(self.kind(), Kind::Dyn | Kind::Any)
    }

    pub(super) fn is_error(&self) -> bool {
        self.kind() == Kind::Error
    }

    pub(in super::super) fn is_nullable(&self) -> bool {
        self.0.nullable
    }

    pub(in super::super) fn accepts(&self, other: &Self) -> bool {
        if self.0.nullable && other.kind() == Kind::Null {
            return true;
        }
        if (self.is_dyn() || self.kind() == Kind::Param) && !other.is_error() {
            return true;
        }
        self.kind() == other.kind()
            && self.name() == other.name()
            && self.params().len() == other.params().len()
            && self
                .params()
                .iter()
                .zip(other.params())
                .all(|(to, from)| to.accepts(from))
    }

    pub(super) fn declared(&self) -> String {
        if self.0.nullable {
            format!("wrapper({})", self.name())
        } else {
            self.name().to_owned()
        }
    }

    pub(in super::super) fn show(&self) -> String {
        match self.kind() {
            Kind::Any => "any".to_owned(),
            Kind::Duration => "duration".to_owned(),
            Kind::Timestamp => "timestamp".to_owned(),
            Kind::Error => "!error!".to_owned(),
            Kind::Null => "null".to_owned(),
            _ if self.params().is_empty() => self.declared(),
            _ => format!("{}({})", self.name(), show_all(self.params())),
        }
    }
}

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.kind() == other.kind()
                && self.name() == other.name()
                && self.params() == other.params())
    }
}

pub(super) fn show_all(types: &[Type]) -> String {
    types.iter().map(Type::show).collect::<Vec<_>>().join(", ")
}
