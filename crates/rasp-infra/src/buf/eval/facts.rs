/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::super::link::Program;
use super::super::option::Place;
use super::{Item, Message, Values};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::buf) enum Aim {
    File = 1,
    Message = 3,
    Field = 4,
    Oneof = 5,
    Enum = 6,
    EnumValue = 7,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::buf) struct Facts {
    targets: u32,
    introduced: i128,
    removed: Option<i128>,
    deprecated: Option<i128>,
}

pub(in crate::buf) enum Life {
    TooOld,
    TooNew,
    Fine,
}

impl Facts {
    pub(in crate::buf) fn allows(&self, aim: Aim) -> bool {
        self.targets == 0 || self.targets & (1 << aim as u32) != 0
    }

    pub(in crate::buf) fn life(&self, edition: i128) -> Life {
        if self.removed.is_some_and(|removed| removed <= edition) {
            Life::TooNew
        } else if self.deprecated.is_some_and(|since| since <= edition)
            || self.introduced <= edition
        {
            Life::Fine
        } else {
            Life::TooOld
        }
    }

    fn support(&mut self, program: &Program<'_>, support: &Message) {
        for slot in &support.slots {
            let name = program.member(slot.member).map(|member| &member.name);
            let Some((name, Item::Enum(edition))) = name.zip(slot.items.first()) else {
                continue;
            };
            match name.as_str() {
                "edition_introduced" => self.introduced = *edition,
                "edition_deprecated" => self.deprecated = Some(*edition),
                "edition_removed" => self.removed = Some(*edition),
                _ => {}
            }
        }
    }
}

pub(super) fn facts(program: &Program<'_>, values: &Values) -> HashMap<usize, Facts> {
    let mut found = HashMap::new();
    for (place, options) in values {
        let Place::Member(at) = place else { continue };
        let mut facts = Facts::default();
        for slot in &options.slots {
            match program.full_name(slot.member) {
                "google.protobuf.FieldOptions.targets" => {
                    for item in &slot.items {
                        if let Item::Enum(target @ 1..=9) = item {
                            facts.targets |= u32::try_from(*target).map_or(0, |target| 1 << target);
                        }
                    }
                }
                "google.protobuf.FieldOptions.feature_support"
                | "google.protobuf.EnumValueOptions.feature_support" => {
                    if let Some(Item::Message(support)) = slot.items.first() {
                        facts.support(program, support);
                    }
                }
                _ => {}
            }
        }
        if facts != Facts::default() {
            found.insert(*at, facts);
        }
    }
    found
}
