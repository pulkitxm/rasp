/*!
Derived from protovalidate-go and cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Copyright 2023-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::descriptors::Descriptors;
use crate::buf::cel::{Answer, Kind, Object, Trouble, Type, Value, lossy};
use crate::buf::eval::{Item, Message};
use crate::buf::link::{Found, Symbol, SymbolKind};
use crate::buf::unit::Edition;
use crate::proto::Keyword;

const SECOND: i64 = 1_000_000_000;
const FIRST: i64 = -62_135_596_800;
const LAST: i64 = 253_402_300_799;

#[expect(
    clippy::cast_possible_truncation,
    reason = "a float field keeps only the precision of a float"
)]
pub(super) fn single(value: f64) -> f32 {
    value as f32
}

pub(super) fn plain(item: &Item, keyword: Keyword) -> Option<Value> {
    Some(match item {
        Item::Bool(value) => Value::Bool(*value),
        Item::Int(value) | Item::Enum(value) => match keyword {
            Keyword::Uint32 | Keyword::Uint64 | Keyword::Fixed32 | Keyword::Fixed64 => {
                Value::Uint(u64::try_from(*value).ok()?)
            }
            _ => Value::Int(i64::try_from(*value).ok()?),
        },
        Item::Float(value) if keyword == Keyword::Float => Value::Double(single(*value).into()),
        Item::Float(value) => Value::Double(*value),
        Item::Text(text) if keyword == Keyword::Bytes => Value::Bytes(text.as_slice().into()),
        Item::Text(text) => Value::text(lossy(text)),
        Item::Message(_) => return None,
    })
}

fn is_zero(value: &Value) -> bool {
    match value {
        Value::Bool(value) => !value,
        Value::Int(value) => *value == 0,
        Value::Uint(value) => *value == 0,
        Value::Double(value) => value.to_bits() == 0,
        Value::Text(text) => text.is_empty(),
        Value::Bytes(bytes) => bytes.is_empty(),
        _ => false,
    }
}

pub(super) fn is_unset(value: &Value) -> bool {
    is_zero(value)
}

fn moment(fields: &[(Rc<str>, Value)]) -> Option<(i64, i64)> {
    let read = |name: &str| match fields.iter().find(|(found, _)| **found == *name) {
        Some((_, Value::Int(value))) => Some(*value),
        Some(_) => None,
        None => Some(0),
    };
    read("seconds").zip(read("nanos"))
}

fn duration(seconds: i64, nanos: i64) -> Value {
    let total = i128::from(seconds) * i128::from(SECOND) + i128::from(nanos);
    let limit = if total < 0 { i64::MIN } else { i64::MAX };
    Value::Duration(i64::try_from(total).unwrap_or(limit))
}

fn timestamp(seconds: i64, nanos: i64) -> Option<Value> {
    let seconds = seconds.checked_add(nanos.div_euclid(SECOND))?;
    let inside = (FIRST..=LAST).contains(&seconds);
    inside.then(|| Value::Timestamp(seconds, nanos.rem_euclid(SECOND)))
}

pub(super) fn blank(ty: &Type) -> Option<Value> {
    if ty.is_nullable() {
        return Value::zero(&Type::simple(ty.kind()));
    }
    match ty.kind() {
        Kind::Dyn | Kind::Any => None,
        _ => Value::zero(ty),
    }
}

impl Descriptors<'_, '_> {
    pub(super) fn found(&self, member: Symbol) -> Option<Found> {
        let links = self.links.get(member.unit)?.as_ref()?;
        links.members.get(member.at).copied()
    }

    pub(super) fn one(&self, item: &Item, found: Found) -> Answer {
        match (item, found) {
            (Item::Message(message), _) => self.object(message),
            (_, Found::Scalar(keyword)) => plain(item, keyword).ok_or(Trouble::Unsure),
            (_, Found::Symbol(symbol)) if symbol.kind == SymbolKind::Enum => {
                plain(item, Keyword::Int32).ok_or(Trouble::Unsure)
            }
            _ => Err(Trouble::Unsure),
        }
    }

    fn entries(&self, items: &[Item]) -> Answer {
        let mut entries = Vec::with_capacity(items.len());
        for item in items {
            let Item::Message(message) = item else {
                return Err(Trouble::Unsure);
            };
            let mut slots = message.slots.iter();
            let (Some(key), Some(value), None) = (slots.next(), slots.next(), slots.next()) else {
                return Err(Trouble::Unsure);
            };
            let read = |slot: &crate::buf::eval::Slot| {
                let found = self.found(slot.member).ok_or(Trouble::Unsure)?;
                self.one(slot.items.first().ok_or(Trouble::Unsure)?, found)
            };
            entries.push((read(key)?, read(value)?));
        }
        Ok(Value::Map(Rc::new(entries)))
    }

    pub(super) fn whole(&self, member: Symbol, items: &[Item]) -> Answer {
        let found = self.found(member).ok_or(Trouble::Unsure)?;
        let is_map = self
            .program
            .member(member)
            .is_some_and(|member| member.entry.is_some());
        if is_map {
            return self.entries(items);
        }
        if self.program.is_repeated(member) {
            let items: Answer<Vec<Value>> =
                items.iter().map(|item| self.one(item, found)).collect();
            return Ok(Value::List(Rc::new(items?)));
        }
        self.one(items.first().ok_or(Trouble::Unsure)?, found)
    }

    fn is_implicit(&self, member: Symbol) -> bool {
        let unit = self.program.units.get(member.unit);
        member.kind != SymbolKind::Extension
            && unit.is_none_or(|unit| unit.edition != Edition::Proto2)
    }

    pub(super) fn fields(&self, message: &Message) -> Answer<Vec<(Rc<str>, Value)>> {
        let mut fields = Vec::with_capacity(message.slots.len());
        for slot in message.slots.iter().filter(|slot| !slot.items.is_empty()) {
            let member = self.program.member(slot.member).ok_or(Trouble::Unsure)?;
            let value = self.whole(slot.member, &slot.items)?;
            if is_zero(&value) && self.is_implicit(slot.member) {
                return Err(Trouble::Unsure);
            }
            let name = if slot.member.kind == SymbolKind::Extension {
                &member.full_name
            } else {
                &member.name
            };
            fields.push((name.as_str().into(), value));
        }
        Ok(fields)
    }

    pub(super) fn object(&self, message: &Message) -> Answer {
        let name = self.program.full_name(message.ty);
        if let Some(known) = name.strip_prefix("google.protobuf.")
            && let "Duration" | "Timestamp" = known
        {
            let mut fields = Vec::new();
            for slot in &message.slots {
                let name = self
                    .program
                    .member(slot.member)
                    .map_or("", |member| &member.name);
                fields.push((name.into(), self.whole(slot.member, &slot.items)?));
            }
            let (seconds, nanos) = moment(&fields).ok_or(Trouble::Unsure)?;
            return if known == "Duration" {
                Ok(duration(seconds, nanos))
            } else {
                timestamp(seconds, nanos).ok_or(Trouble::Unsure)
            };
        }
        let ty = Type::object(name);
        if ty.is_nullable() {
            let value = message.slots.first().and_then(|slot| slot.items.first());
            let zero = || blank(&ty).ok_or(Trouble::Unsure);
            return value.map_or_else(zero, |item| {
                let member = message.slots.first().map(|slot| slot.member);
                let found = member.and_then(|member| self.found(member));
                self.one(item, found.ok_or(Trouble::Unsure)?)
            });
        }
        if ty.kind() != Kind::Struct {
            return Err(Trouble::Unsure);
        }
        Ok(Value::Message(Rc::new(Object {
            name: name.into(),
            fields: self.fields(message)?,
        })))
    }
}
