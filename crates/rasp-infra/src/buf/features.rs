/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::option::{OptionUse, Place};
use super::unit::{Edition, MemberKind, Unit, canonical};
use crate::proto::tree::Expr;

const ENCODING: &str = "message_encoding";
const PRESENCE: &str = "field_presence";

#[derive(Debug, Default)]
pub(super) struct Features<'a> {
    encoding: HashMap<Place, &'a str>,
    presence: HashMap<Place, &'a str>,
}

impl<'a> Features<'a> {
    pub(super) fn new(unit: &Unit<'a>, options: &[OptionUse<'a>]) -> Self {
        let mut features = Self::default();
        if unit.edition < Edition::Edition2023 {
            return features;
        }
        let tokens = unit.tokens();
        for option in options {
            let path = canonical(tokens, option.path);
            let Some(value) = option.value else { continue };
            if let Some(name) = path.strip_prefix("features.") {
                features.set(option.place, name, tokens.slice(value.span(tokens)));
            } else if path == "features"
                && let Expr::Dict(dict) = value
            {
                for field in &dict.fields {
                    if let (Some(key), Some(value)) = (&field.value.key, &field.value.value) {
                        let name = tokens.slice(key.span(tokens));
                        features.set(option.place, name, tokens.slice(value.span(tokens)));
                    }
                }
            }
        }
        features
    }

    fn set(&mut self, place: Place, name: &str, value: &'a str) {
        match name {
            ENCODING => _ = self.encoding.insert(place, value),
            PRESENCE => _ = self.presence.insert(place, value),
            _ => {}
        }
    }

    pub(super) fn is_required(&self, unit: &Unit<'_>, at: usize) -> bool {
        let Some(member) = unit.members.get(at) else {
            return false;
        };
        let tokens = unit.tokens();
        let label = member.def.and_then(|def| def.ty.as_ref());
        member.kind != MemberKind::EnumValue
            && (label.is_some_and(|ty| {
                ty.prefixes()
                    .any(|prefix| tokens.is(prefix, crate::proto::Keyword::Required))
            }) || self.presence.get(&Place::Member(at)) == Some(&"LEGACY_REQUIRED"))
    }

    pub(super) fn is_delimited(&self, unit: &Unit<'_>, at: usize) -> bool {
        let Some(member) = unit.members.get(at) else {
            return false;
        };
        if member.group {
            return true;
        }
        if self.encoding.is_empty() || member.def.is_none() || member.entry.is_some() {
            return false;
        }
        let mut places = vec![Place::Member(at)];
        places.extend(member.oneof.map(Place::Oneof));
        let mut parent = member.parent;
        while let Some(at) = parent {
            places.push(Place::Type(at));
            parent = unit.types.get(at).and_then(|ty| ty.parent);
        }
        places.push(Place::File);
        places.iter().find_map(|place| self.encoding.get(place)) == Some(&"DELIMITED")
    }
}
