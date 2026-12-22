/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeMap;

use super::names;
use crate::buf::eval::{Item, Message};
use crate::buf::link::Program;
use crate::buf::unit::integer_of;

#[derive(Debug)]
pub(super) struct Rules<'m> {
    pub(super) kind: &'static str,
    slots: BTreeMap<i32, &'m [Item]>,
}

pub(super) fn number_of(program: &Program<'_>, member: crate::buf::link::Symbol) -> Option<i32> {
    let unit = program.units.get(member.unit)?;
    let value = program.member(member)?.def?.value.as_ref()?;
    i32::try_from(integer_of(unit.tokens(), value)?).ok()
}

impl<'m> Rules<'m> {
    pub(super) fn new(program: &Program<'_>, message: &'m Message, kind: &'static str) -> Self {
        let mut slots = BTreeMap::new();
        for slot in &message.slots {
            if let Some(number) = number_of(program, slot.member)
                && names::field(kind, number).is_some()
                && !slot.items.is_empty()
            {
                slots.insert(number, slot.items.as_slice());
            }
        }
        Self { kind, slots }
    }

    pub(super) fn count(&self) -> usize {
        self.slots.len()
    }

    pub(super) fn numbers(&self) -> impl Iterator<Item = i32> {
        self.slots.keys().copied()
    }

    pub(super) fn kind_number(&self) -> Option<i32> {
        self.numbers().find(|number| *number <= 22 || *number == 28)
    }

    pub(super) fn items(&self, number: i32) -> &'m [Item] {
        self.slots.get(&number).copied().unwrap_or_default()
    }

    pub(super) fn named(&self, name: &str) -> Option<(i32, &'m Item)> {
        let number = names::number(self.kind, name)?;
        Some((number, self.items(number).first()?))
    }

    pub(super) fn flag(&self, name: &str) -> bool {
        matches!(self.named(name), Some((_, Item::Bool(true))))
    }

    pub(super) fn integer(&self, name: &str) -> Option<i128> {
        match self.named(name)?.1 {
            Item::Int(number) | Item::Enum(number) => Some(*number),
            _ => None,
        }
    }

    pub(super) fn text(&self, name: &str) -> Option<&'m [u8]> {
        match self.named(name)?.1 {
            Item::Text(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn message(
        &self,
        program: &Program<'_>,
        number: i32,
        kind: &'static str,
    ) -> Option<Self> {
        match self.items(number).first()? {
            Item::Message(message) => Some(Self::new(program, message, kind)),
            _ => None,
        }
    }
}
