/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::super::eval::{Item, Slot};
use super::super::features::Visibility;
use super::super::link::Found;
use super::Verifier;
use super::ranges::{Numbers, tags};
use crate::proto::tree::Type as TypeExpr;
use crate::proto::{Keyword, Span, escape_of};

const LAST_FIELD: i128 = 536_870_911;

impl Verifier<'_, '_> {
    pub(super) fn visibility(&mut self) {
        let unit = self.unit;
        if unit.visibility != Visibility::Strict {
            return;
        }
        let tokens = self.tokens();
        let mut spaces = HashMap::new();
        for ty in &unit.types {
            let Some(parent) = ty.parent.filter(|_| ty.visibility == Some(Keyword::Export)) else {
                continue;
            };
            let mut prefixes = ty.def.ty.iter().flat_map(TypeExpr::prefixes);
            let Some(modifier) = prefixes.find(|prefix| tokens.is(*prefix, Keyword::Export)) else {
                continue;
            };
            let span = tokens.span(modifier);
            if !ty.is_enum {
                self.issue(span, "nested message type marked as exported");
                continue;
            }
            let is_space = unit.types.get(parent).is_some_and(|parent| {
                let is_local = match parent.visibility {
                    Some(keyword) => keyword == Keyword::Local,
                    None => unit.visibility.is_local(),
                };
                parent.parent.is_none() && is_local
            });
            if is_space {
                let problem = spaces
                    .entry(parent)
                    .or_insert_with(|| self.name_space(parent));
                if let Some(text) = problem {
                    self.issue(span, text.clone());
                }
            } else {
                self.issue(span, "nested enum type marked as exported");
            }
        }
    }

    fn name_space(&self, parent: usize) -> Option<String> {
        let mut reserved = tags(self.unit, parent, Numbers::Field);
        reserved.retain(|tags| !tags.extensions);
        reserved.sort_by_key(|tags| (tags.first, tags.last));
        let mut gap = 1;
        for tags in &reserved {
            if gap < tags.first {
                break;
            }
            gap = tags.last + 1;
        }
        if gap < LAST_FIELD {
            let name = &self.unit.types.get(parent)?.full_name;
            Some(format!(
                "message type `{name}` does not reserve all field numbers"
            ))
        } else {
            (reserved.len() != 1).then(|| "expected exactly one reserved range".to_owned())
        }
    }

    pub(super) fn unicode(&mut self, slot: &Slot) {
        if self.element(slot.member) != Found::Scalar(Keyword::String) {
            return;
        }
        for (item, mark) in slot.items.iter().zip(&slot.marks) {
            let Item::Text(text) = item else { continue };
            let Err(error) = std::str::from_utf8(text) else {
                continue;
            };
            let unit = slot.member.unit;
            let is_unicode = self
                .program
                .units
                .get(unit)
                .zip(self.links.get(unit).and_then(Option::as_ref))
                .is_some_and(|(unit, linked)| linked.features.is_unicode(unit, slot.member.at));
            if !is_unicode {
                return;
            }
            let written = self.tokens().slice(mark.value);
            let byte = text.get(error.valid_up_to()).copied();
            let escape = byte.and_then(|byte| escape_of(written, byte));
            let span = escape.map_or(mark.value, |escape| Span {
                start: mark.value.start + escape.start,
                end: mark.value.start + escape.end,
            });
            self.issue(span, "non-UTF-8 string literal");
        }
    }
}
