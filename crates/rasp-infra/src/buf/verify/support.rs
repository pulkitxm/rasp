/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::eval::{Item, Mark, Message, Slot};
use super::super::link::{Found, Issue, Symbol, SymbolKind};
use super::super::option::Place;
use super::super::unit::MemberKind;
use super::Verifier;
use crate::limit;
use crate::proto::Span;

const INTRODUCED: &str = "edition_introduced";
const DEPRECATED: &str = "edition_deprecated";
const REMOVED: &str = "edition_removed";
const WARNING: &str = "deprecation_warning";
const ERROR: &str = "removal_error";

#[derive(Clone, Copy, Default)]
struct Support<'v> {
    introduced: Option<&'v Slot>,
    deprecated: Option<&'v Slot>,
    removed: Option<&'v Slot>,
    warning: Option<&'v Slot>,
    error: Option<&'v Slot>,
}

fn edition(slot: Option<&Slot>) -> i128 {
    match slot.and_then(|slot| slot.items.first()) {
        Some(Item::Enum(edition) | Item::Int(edition)) => *edition,
        _ => 0,
    }
}

fn mark(slot: Option<&Slot>) -> Option<Mark> {
    slot?.marks.first().copied()
}

impl Support<'_> {
    fn over(self, field: Self) -> Self {
        Self {
            introduced: self.introduced.or(field.introduced),
            deprecated: self.deprecated.or(field.deprecated),
            removed: self.removed.or(field.removed),
            warning: self.warning.or(field.warning),
            error: self.error.or(field.error),
        }
    }

    fn problems(&self) -> Vec<(Option<Span>, String)> {
        let mut found = Vec::new();
        let mut requires = |slot, name, missing| {
            let text = format!("`{name}` requires `{missing}` to be set");
            found.push((mark(slot).map(|mark| mark.key), text));
        };
        let (introduced, deprecated, removed) = (
            edition(self.introduced),
            edition(self.deprecated),
            edition(self.removed),
        );
        match (self.deprecated, self.warning) {
            (Some(_), None) => requires(self.deprecated, DEPRECATED, WARNING),
            (None, Some(_)) => requires(self.warning, WARNING, DEPRECATED),
            _ => {}
        }
        match (self.removed, self.error) {
            (Some(_), None) if introduced != removed => requires(self.removed, REMOVED, ERROR),
            (None, Some(_)) => requires(self.error, ERROR, REMOVED),
            _ => {}
        }
        let mut order = |slot, text: String| found.push((mark(slot).map(|mark| mark.value), text));
        let has = |slot: Option<&Slot>| slot.is_some();
        if has(self.deprecated) && has(self.introduced) && deprecated < introduced {
            let text = format!("`{DEPRECATED}` must not be before `{INTRODUCED}`");
            order(self.deprecated, text);
        }
        if has(self.removed) && has(self.deprecated) && deprecated >= removed {
            let text = format!("`{DEPRECATED}` must be before `{REMOVED}`");
            order(self.deprecated, text);
        }
        if has(self.removed) && has(self.introduced) && removed < introduced {
            let text = format!("`{REMOVED}` must not be before `{INTRODUCED}`");
            order(self.removed, text);
        }
        found
    }
}

impl<'v> Verifier<'v, '_> {
    fn support(&self, member: Symbol) -> Option<Support<'v>> {
        let evaluated = self.evaluated.get(member.unit)?.as_ref()?;
        let options: &'v Message = evaluated.values.get(&Place::Member(member.at))?;
        let slot = options.slots.iter().find(|slot| {
            matches!(
                self.program.full_name(slot.member),
                "google.protobuf.FieldOptions.feature_support"
                    | "google.protobuf.EnumValueOptions.feature_support"
            )
        });
        let Item::Message(message) = slot?.items.first()? else {
            return None;
        };
        let mut support = Support::default();
        for slot in &message.slots {
            let name = self.program.member(slot.member)?.name.as_str();
            let place = match name {
                INTRODUCED => &mut support.introduced,
                DEPRECATED => &mut support.deprecated,
                REMOVED => &mut support.removed,
                WARNING => &mut support.warning,
                ERROR => &mut support.error,
                _ => continue,
            };
            *place = Some(slot);
        }
        Some(support)
    }

    pub(super) fn feature_support(&mut self) {
        for (at, member) in self.unit.members.iter().enumerate() {
            if limit::step() {
                return;
            }
            let symbol = Symbol {
                kind: match member.kind {
                    MemberKind::Field => SymbolKind::Field,
                    MemberKind::Extension => SymbolKind::Extension,
                    MemberKind::EnumValue => SymbolKind::EnumValue,
                },
                unit: self.at,
                at,
            };
            let Some(support) = self.support(symbol) else {
                continue;
            };
            let is_value = member.kind == MemberKind::EnumValue;
            let element = (!is_value).then(|| self.element(symbol));
            if element == Some(Found::Missing) {
                continue;
            }
            for (span, text) in support.problems() {
                if let Some(span) = span {
                    self.issue(span, text);
                }
            }
            if let Some(Found::Symbol(ty)) = element {
                self.support_of_values(&member.name, support, ty);
            }
        }
    }

    fn support_of_values(&mut self, field: &str, support: Support<'v>, symbol: Symbol) {
        let Some(unit) = self.program.units.get(symbol.unit) else {
            return;
        };
        let Some(ty) = unit.types.get(symbol.at).filter(|ty| ty.is_enum) else {
            return;
        };
        for at in &ty.members {
            if limit::step() {
                return;
            }
            let value = Symbol {
                kind: SymbolKind::EnumValue,
                unit: symbol.unit,
                at: *at,
            };
            let (Some(own), Some(member)) = (self.support(value), unit.members.get(*at)) else {
                continue;
            };
            let name = &member.name;
            let whole = own.over(support);
            let mut issues = Vec::new();
            if own.problems().is_empty() {
                let span = self.program.definition(value);
                let texts = whole.problems().into_iter().map(|(_, text)| text);
                issues.extend(texts.map(|text| (span, text)));
            }
            let mut widens = |slot, text| issues.push((mark(slot).map(|mark| mark.value), text));
            if edition(whole.introduced) < edition(support.introduced) {
                let text = format!("`{name}` is introduced before `{field}`");
                widens(whole.introduced, text);
            }
            for (slot, limit, what) in [
                (whole.removed, support.removed, "removed"),
                (whole.deprecated, support.deprecated, "deprecated"),
            ] {
                if limit.is_some() && edition(slot) > edition(limit) {
                    widens(slot, format!("`{name}` is {what} after `{field}`"));
                }
            }
            for (span, message) in issues {
                if let Some(span) = span {
                    self.issues.push(Issue {
                        span,
                        message,
                        unit: Some(value.unit),
                    });
                }
            }
        }
    }
}
