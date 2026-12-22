/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use crate::buf::check::{Analysis, Checker};
use crate::buf::link::{Found, Program, Symbol, SymbolKind};
use crate::buf::unit::{Edition, MemberKind};
use crate::proto::Keyword;

const WRAPPERS: &[(i32, Keyword, &str)] = &[
    (1, Keyword::Float, "FloatValue"),
    (2, Keyword::Double, "DoubleValue"),
    (3, Keyword::Int32, "Int32Value"),
    (4, Keyword::Int64, "Int64Value"),
    (5, Keyword::Uint32, "UInt32Value"),
    (6, Keyword::Uint64, "UInt64Value"),
    (13, Keyword::Bool, "BoolValue"),
    (14, Keyword::String, "StringValue"),
    (15, Keyword::Bytes, "BytesValue"),
];
const PLAIN: &[(i32, Keyword)] = &[
    (7, Keyword::Sint32),
    (8, Keyword::Sint64),
    (9, Keyword::Fixed32),
    (10, Keyword::Fixed64),
    (11, Keyword::Sfixed32),
    (12, Keyword::Sfixed64),
];
const KNOWN: &[(i32, &str)] = &[
    (20, "Any"),
    (21, "Duration"),
    (22, "Timestamp"),
    (28, "FieldMask"),
];
const ENUM_RULES: i32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Single,
    List,
    Map,
}

type Inner<'s> = (Element<'s>, Symbol);

#[derive(Debug)]
pub(super) struct Slot<'s> {
    pub(super) member: Symbol,
    pub(super) shape: Shape,
    pub(super) extension: bool,
    pub(super) presence: bool,
    pub(super) oneof: Option<&'s str>,
    element: Element<'s>,
    entry: Option<(Inner<'s>, Inner<'s>, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element<'s> {
    Scalar(Keyword),
    Enum,
    Message(&'s str),
}

fn element<'s>(program: &'s Program<'_>, found: Found) -> Option<Element<'s>> {
    match found {
        Found::Scalar(keyword) => Some(Element::Scalar(keyword)),
        Found::Symbol(symbol) if symbol.kind == SymbolKind::Enum => Some(Element::Enum),
        Found::Symbol(symbol) => Some(Element::Message(program.full_name(symbol))),
        Found::Missing | Found::Unknown => None,
    }
}

impl Element<'_> {
    fn show(self) -> String {
        match self {
            Self::Scalar(keyword) => keyword.as_str().to_owned(),
            Self::Enum => "enum".to_owned(),
            Self::Message(name) => name.to_owned(),
        }
    }

    fn accepts(self, rules: i32) -> bool {
        match self {
            Self::Enum => rules == ENUM_RULES,
            Self::Scalar(keyword) => {
                WRAPPERS
                    .iter()
                    .any(|(number, found, _)| *number == rules && *found == keyword)
                    || PLAIN.contains(&(rules, keyword))
            }
            Self::Message(name) => name.strip_prefix("google.protobuf.").is_some_and(|name| {
                WRAPPERS
                    .iter()
                    .any(|(number, _, found)| *number == rules && *found == name)
                    || KNOWN.contains(&(rules, name))
            }),
        }
    }
}

impl<'s> Slot<'s> {
    pub(super) fn new<'a>(
        checker: &Checker<'s, 'a>,
        file: &Analysis<'s, 'a>,
        symbol: Symbol,
    ) -> Option<Self> {
        let program = checker.program;
        let unit = file.unit;
        let member = unit.members.get(symbol.at)?;
        let ty = member.def.and_then(|def| def.ty.as_ref());
        let labelled = |word: Keyword| {
            ty.is_some_and(|ty| ty.prefixes().any(|label| unit.tokens().is(label, word)))
        };
        let shape = if member.entry.is_some() {
            Shape::Map
        } else if labelled(Keyword::Repeated) {
            Shape::List
        } else {
            Shape::Single
        };
        let entry = member.entry.and_then(|entry| unit.types.get(entry));
        let mut inner = entry.into_iter().flat_map(|entry| &entry.members);
        let mut next = || {
            let at = *inner.next()?;
            let found = file.linked.members.get(at)?;
            Some((element(program, *found)?, Symbol { at, ..symbol }))
        };
        let entry = next().zip(next()).map(|(key, value)| {
            let tracked = unit.edition != Edition::Proto3
                && !member
                    .entry
                    .is_some_and(|entry| file.features.is_implicit_in(unit, entry));
            (key, value, tracked)
        });
        let own = match entry {
            Some(_) => Element::Message(""),
            None => element(program, *file.linked.members.get(symbol.at)?)?,
        };
        let tracked = match unit.edition {
            Edition::Proto3 => labelled(Keyword::Optional),
            _ => !file.features.is_implicit(unit, symbol.at),
        };
        let oneof = member.oneof.and_then(|oneof| unit.oneofs.get(oneof));
        Some(Self {
            member: symbol,
            shape,
            extension: member.kind == MemberKind::Extension,
            presence: shape == Shape::Single
                && (tracked || oneof.is_some() || matches!(own, Element::Message(_))),
            oneof: oneof.map(|oneof| oneof.name.as_str()),
            element: own,
            entry,
        })
    }

    pub(super) fn show(&self) -> String {
        match self.entry {
            Some(((key, _), (value, _), _)) => format!("map<{}, {}>", key.show(), value.show()),
            None => self.element.show(),
        }
    }

    pub(super) fn accepts(&self, rules: i32) -> bool {
        self.element.accepts(rules)
    }

    pub(super) fn is_message(&self) -> bool {
        matches!(self.element, Element::Message(_))
    }

    pub(super) fn is_wrapper(&self) -> bool {
        WRAPPERS
            .iter()
            .any(|(number, _, _)| self.is_message() && self.accepts(*number))
    }

    pub(super) fn entry(&self) -> Option<(Self, Self)> {
        let (key, value, tracked) = self.entry?;
        let single = |(element, member): Inner<'s>| Self {
            member,
            shape: Shape::Single,
            extension: false,
            presence: tracked || matches!(element, Element::Message(_)),
            oneof: None,
            element,
            entry: None,
        };
        Some((single(key), single(value)))
    }
}
