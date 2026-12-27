/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::super::eval::Item;
use super::super::features::Feature;
use super::super::link::{Found, Symbol, SymbolKind};
use super::super::names::quote;
use super::super::unit::{Edition, MemberKind};
use super::image::{At, Side};
use super::value::Value;
use crate::limit;
use crate::proto::Keyword;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Scalar(Keyword),
    Enum,
    Message,
    Group,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cardinality {
    Explicit,
    Implicit,
    Required,
    Repeated,
    Map,
}

impl Cardinality {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Explicit => "optional with explicit presence",
            Self::Implicit => "optional with implicit presence",
            Self::Required => "required",
            Self::Repeated => "repeated",
            Self::Map => "map",
        }
    }

    pub(super) fn wire(self) -> u8 {
        match self {
            Self::Explicit | Self::Implicit => 1,
            Self::Required => 2,
            Self::Repeated | Self::Map => 3,
        }
    }

    pub(super) fn json(self) -> u8 {
        if self == Self::Map { 4 } else { self.wire() }
    }
}

impl Kind {
    pub(super) fn is(self, keyword: Keyword) -> bool {
        self == Self::Scalar(keyword)
    }

    pub(super) fn is_named(self) -> bool {
        !matches!(self, Self::Scalar(_))
    }

    pub(super) fn is_long_integer(self) -> bool {
        matches!(
            self,
            Self::Scalar(
                Keyword::Int64
                    | Keyword::Sint64
                    | Keyword::Uint64
                    | Keyword::Fixed64
                    | Keyword::Sfixed64
            )
        )
    }

    pub(super) fn wire(self) -> u8 {
        match self {
            Self::Scalar(keyword) => match keyword {
                Keyword::Sint32 | Keyword::Sint64 => 2,
                Keyword::String => 3,
                Keyword::Bytes => 4,
                Keyword::Fixed32 | Keyword::Sfixed32 => 5,
                Keyword::Fixed64 | Keyword::Sfixed64 => 6,
                Keyword::Double => 7,
                Keyword::Float => 8,
                _ => 1,
            },
            Self::Group => 9,
            Self::Message => 10,
            Self::Enum => 11,
        }
    }

    pub(super) fn json(self) -> u8 {
        match self {
            Self::Scalar(keyword) => match keyword {
                Keyword::Int64 | Keyword::Uint64 => 2,
                Keyword::Fixed32 | Keyword::Sfixed32 => 3,
                Keyword::Fixed64 | Keyword::Sfixed64 => 4,
                Keyword::Bool => 5,
                Keyword::Sint32 => 6,
                Keyword::Sint64 => 7,
                Keyword::String => 8,
                Keyword::Bytes => 9,
                Keyword::Double => 10,
                Keyword::Float => 11,
                _ => 1,
            },
            Self::Group => 12,
            Self::Message => 13,
            Self::Enum => 14,
        }
    }

    pub(super) fn name(self, edition: Edition) -> &'static str {
        match self {
            Self::Scalar(keyword) => keyword.as_str(),
            Self::Enum => "enum",
            Self::Message => "message",
            Self::Group if edition == Edition::Proto2 => "group",
            Self::Group => "message (delimited encoding)",
        }
    }
}

impl Side<'_> {
    pub(super) fn kind(&self, field: At) -> Option<Kind> {
        match self.found(field) {
            Found::Scalar(keyword) => Some(Kind::Scalar(keyword)),
            Found::Symbol(symbol) if symbol.kind == SymbolKind::Enum => Some(Kind::Enum),
            Found::Symbol(_) => {
                let (unit, linked) = self.unit(field.unit).zip(self.linked(field.unit))?;
                let is_group = linked.features.is_delimited(unit, field.at);
                Some(if is_group { Kind::Group } else { Kind::Message })
            }
            Found::Missing | Found::Unknown => None,
        }
    }

    pub(super) fn has_label(&self, field: At, label: Keyword) -> bool {
        let ty = self
            .member(field)
            .and_then(|member| member.def?.ty.as_ref());
        ty.zip(self.tokens(field.unit)).is_some_and(|(ty, tokens)| {
            let mut prefixes = ty.prefixes();
            prefixes.any(|prefix| tokens.is(prefix, label))
        })
    }

    pub(super) fn is_marked_required(&self, field: At) -> bool {
        self.has_label(field, Keyword::Required)
    }

    pub(super) fn is_map_entry_field(&self, field: At) -> bool {
        self.map_field(field).is_some()
    }

    pub(super) fn cardinality(&self, field: At, kind: Kind) -> Option<Cardinality> {
        let member = self.member(field)?;
        if member.entry.is_some() {
            return Some(Cardinality::Map);
        }
        if self.has_label(field, Keyword::Repeated) {
            return Some(Cardinality::Repeated);
        }
        if self.is_marked_required(field) {
            return Some(Cardinality::Required);
        }
        if member.kind == MemberKind::Extension {
            return Some(Cardinality::Explicit);
        }
        let presence = self.field_feature(field, Feature::Presence);
        if presence == Some("LEGACY_REQUIRED") {
            return Some(Cardinality::Required);
        }
        let is_explicit = match self.edition(field.unit) {
            Edition::Proto2 => true,
            Edition::Proto3 => self.has_label(field, Keyword::Optional),
            _ => presence != Some("IMPLICIT"),
        };
        let is_message = matches!(kind, Kind::Message | Kind::Group);
        Some(if is_explicit || is_message || member.oneof.is_some() {
            Cardinality::Explicit
        } else {
            Cardinality::Implicit
        })
    }

    pub(super) fn json_name(&self, field: At) -> Option<String> {
        let evaluated = self.evaluated(field.unit)?;
        Some(match evaluated.json_names.get(&field.at) {
            Some(Item::Text(text)) => String::from_utf8_lossy(text).into_owned(),
            _ => super::super::verify::json_name(&self.member(field)?.name),
        })
    }

    pub(super) fn enum_values(&self, ty: At) -> impl Iterator<Item = (i128, &str, At)> {
        let members = self.ty(ty).into_iter().flat_map(|ty| &ty.members);
        members
            .take_while(|_| !limit::step())
            .filter_map(move |at| {
                let at = At { at: *at, ..ty };
                Some((self.number(at)?, self.member(at)?.name.as_str(), at))
            })
    }

    fn value_at(&self, ty: At, number: i128) -> Option<At> {
        let mut numbers = self.numbers.borrow_mut();
        let known = numbers.entry(ty).or_insert_with(|| {
            let mut first = HashMap::new();
            for (number, _, at) in self.enum_values(ty) {
                first.entry(number).or_insert(at.at);
            }
            first
        });
        Some(At {
            at: *known.get(&number)?,
            ..ty
        })
    }

    fn enum_default(&self, field: At, symbol: Symbol) -> Option<Value> {
        let ty = Self::type_symbol(symbol);
        let set = self.evaluated(field.unit)?.defaults.get(&field.at);
        let (number, at) = if let Some(Item::Enum(set) | Item::Int(set)) = set {
            (*set, self.value_at(ty, *set)?)
        } else {
            let (number, _, at) = self.enum_values(ty).next()?;
            (number, at)
        };
        let text = format!("{}.{}", self.ty(ty)?.name, self.member(at)?.name);
        Some(Value::Enum(number, text))
    }

    pub(super) fn default(&self, field: At, kind: Kind) -> Option<Value> {
        if matches!(
            self.cardinality(field, kind)?,
            Cardinality::Repeated | Cardinality::Map
        ) {
            return None;
        }
        let keyword = match kind {
            Kind::Message | Kind::Group => return None,
            Kind::Enum => {
                let Found::Symbol(symbol) = self.found(field) else {
                    return None;
                };
                return self.enum_default(field, symbol);
            }
            Kind::Scalar(keyword) => keyword,
        };
        let set = self.evaluated(field.unit)?.defaults.get(&field.at);
        Some(Value::new(keyword, set))
    }

    pub(super) fn field_text(&self, field: At, with_name: bool) -> String {
        let Some(member) = self.member(field) else {
            return String::new();
        };
        let (noun, name, owner) = if member.kind == MemberKind::Extension {
            let extendee = self.extendee(field).unwrap_or_default();
            ("Extension", &member.full_name, extendee)
        } else {
            let owner = member.parent.and_then(|at| self.ty(At { at, ..field }));
            let owner = owner.map_or("", |owner| owner.name.as_str());
            ("Field", &member.name, owner)
        };
        let number = self.number(field).unwrap_or_default();
        let name = if with_name {
            format!(" with name {}", quote(name))
        } else {
            String::new()
        };
        format!("{noun} \"{number}\"{name} on message {}", quote(owner))
    }
}
