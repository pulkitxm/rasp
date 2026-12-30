/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::features::Feature;
use super::super::link::SymbolKind;
use super::super::names::append;
use super::super::option::Place;
use super::super::unit::{Edition, MemberKind};
use super::Verifier;
use crate::limit;
use crate::proto::tree::Path;

const FIELDS_PER_MESSAGE: usize = 1500;
const ONEOFS_PER_MESSAGE: usize = 1000;
const FIELDS_PER_ONEOF: usize = 1200;
const VALUES_PER_ENUM: usize = 1700;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Style {
    Legacy,
    Style2024,
    Style2026,
}

fn is_pascal(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn is_snaked(name: &str, letter: fn(&char) -> bool) -> bool {
    let mut previous = '_';
    for c in name.chars() {
        let good = if previous == '_' {
            letter(&c)
        } else {
            letter(&c) || c.is_ascii_digit() || c == '_'
        };
        if !good {
            return false;
        }
        previous = c;
    }
    !name.is_empty() && previous != '_'
}

fn is_snake(name: &str) -> bool {
    is_snaked(name, char::is_ascii_lowercase)
}

fn is_screaming(name: &str) -> bool {
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == name.len() || rest.is_empty() {
        return !name.is_empty() && (rest.is_empty() || is_snaked(name, char::is_ascii_uppercase));
    }
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    is_snaked(rest, char::is_ascii_uppercase)
}

impl Verifier<'_, '_> {
    fn style_named(value: Option<&str>, default: Style) -> Style {
        match value {
            Some("STYLE2024") => Style::Style2024,
            Some("STYLE2026") => Style::Style2026,
            Some(_) => Style::Legacy,
            None => default,
        }
    }

    fn name_issue(&mut self, name: Option<Path>, text: impl Into<String>) {
        if let Some(name) = name {
            self.issue(name.span(self.tokens()), text);
        }
    }

    pub(super) fn style(&mut self) {
        let unit = self.unit;
        let default = match unit.edition {
            Edition::Proto2 | Edition::Proto3 => return,
            Edition::Edition2023 => Style::Legacy,
            Edition::Edition2024 => Style::Style2024,
            Edition::Edition2026 => Style::Style2026,
        };
        let file = self.features.own(Place::File, Feature::Naming);
        let file_style = Self::style_named(file, default);
        if file_style >= Style::Style2024
            && !unit.package.is_empty()
            && !unit.package.split('.').all(is_snake)
        {
            let name = unit.package_decl.and_then(|package| package.path);
            self.name_issue(name, "package name should be lower_snake_case");
        }
        for (at, service) in unit.services.iter().enumerate() {
            let own = self.features.own(Place::Service(at), Feature::Naming);
            let style = Self::style_named(own, file_style);
            if style >= Style::Style2024 && !is_pascal(&service.name) {
                self.name_issue(service.def.name, "service name should be PascalCase");
            }
            for at in &service.methods {
                let own = self.features.own(Place::Method(*at), Feature::Naming);
                let style = Self::style_named(own, style);
                let Some(method) = unit.methods.get(*at) else {
                    continue;
                };
                if style >= Style::Style2024 && !is_pascal(&method.name) {
                    self.name_issue(method.def.name, "RPC method name should be PascalCase");
                }
            }
        }
        for at in 0..unit.types.len() {
            if limit::step() {
                return;
            }
            self.type_style(at, default);
        }
        for at in 0..unit.members.len() {
            if limit::step() {
                return;
            }
            self.member_style(at, default);
        }
    }

    fn type_style(&mut self, at: usize, default: Style) {
        let unit = self.unit;
        let Some(ty) = unit.types.get(at).filter(|ty| ty.map_field.is_none()) else {
            return;
        };
        let value = self.features.inherited(unit, Some(at), Feature::Naming);
        let style = Self::style_named(value, default);
        let noun = if ty.is_enum { "enum" } else { "message" };
        if style >= Style::Style2024 && !is_pascal(&ty.name) {
            let text = format!("{noun} type name should be PascalCase");
            self.name_issue(ty.def.name, text);
        }
        for at in &ty.oneofs {
            let Some(oneof) = unit.oneofs.get(*at) else {
                continue;
            };
            let own = self.features.own(Place::Oneof(*at), Feature::Naming);
            let style = Self::style_named(own, style);
            if style >= Style::Style2024 && !is_snake(&oneof.name) {
                self.name_issue(oneof.def.name, "oneof name should be snake_case");
            }
            if style == Style::Style2026 {
                self.collision(oneof.parent, "oneof", &oneof.name, oneof.def.name);
            }
        }
        self.limits(at);
    }

    fn limits(&mut self, at: usize) {
        let unit = self.unit;
        let Some(ty) = unit.types.get(at) else { return };
        if unit.edition < Edition::Edition2026 {
            return;
        }
        let legacy = Some("LEGACY_NO_EXPLICIT_LIMITS");
        let value = self.features.inherited(unit, Some(at), Feature::Limits);
        let checks: &[(&str, usize, usize)] = if value == legacy {
            &[]
        } else if ty.is_enum {
            &[("enum values", ty.members.len(), VALUES_PER_ENUM)]
        } else {
            &[
                ("fields", ty.members.len(), FIELDS_PER_MESSAGE),
                ("oneofs", ty.oneofs.len(), ONEOFS_PER_MESSAGE),
            ]
        };
        for (what, count, limit) in checks {
            if count > limit {
                let text = format!("number of {what} exceeds the limit of {limit}");
                self.name_issue(ty.def.name, text);
            }
        }
        for at in &ty.oneofs {
            let own = self.features.own(Place::Oneof(*at), Feature::Limits);
            let count = unit.oneofs.get(*at).map_or(0, |oneof| oneof.members);
            if count > FIELDS_PER_ONEOF && own.or(value) != legacy {
                let text =
                    format!("number of fields in oneof exceeds the limit of {FIELDS_PER_ONEOF}");
                self.name_issue(unit.oneofs.get(*at).and_then(|oneof| oneof.def.name), text);
            }
        }
    }

    fn member_style(&mut self, at: usize, default: Style) {
        let unit = self.unit;
        let Some(member) = unit.members.get(at) else {
            return;
        };
        let Some(def) = member.def else { return };
        let value = self.features.of_member(unit, at, Feature::Naming);
        let style = Self::style_named(value, default);
        if style < Style::Style2024 {
            return;
        }
        let parent = member.parent.and_then(|parent| unit.types.get(parent));
        let kind = match member.kind {
            MemberKind::Field if parent.is_some_and(|parent| parent.is_enum) => {
                MemberKind::EnumValue
            }
            kind => kind,
        };
        let noun = match kind {
            MemberKind::EnumValue => {
                if !is_screaming(&member.name) {
                    let text = "enum value name should be SCREAMING_SNAKE_CASE";
                    self.name_issue(def.name, text);
                }
                return;
            }
            MemberKind::Field => "field",
            MemberKind::Extension => "extension",
        };
        if !member.group && !is_snake(&member.name) {
            self.name_issue(def.name, format!("{noun} name should be snake_case"));
        }
        if style == Style::Style2026
            && member.kind == MemberKind::Field
            && let Some(parent) = member.parent
        {
            self.collision(parent, noun, &member.name, def.name);
        }
    }

    fn collision(&mut self, ty: usize, noun: &str, name: &str, at: Option<Path>) {
        let unit = self.unit;
        let Some(ty) = unit.types.get(ty) else { return };
        let exists = |name: &str| {
            let name = append(&ty.full_name, name);
            let mut found = self.program.symbol(&name);
            found.any(|symbol| {
                symbol.unit == self.at
                    && matches!(symbol.kind, SymbolKind::Field | SymbolKind::Oneof)
            })
        };
        if name == "descriptor" {
            self.name_issue(at, format!("{noun} cannot be named `descriptor`"));
            return;
        }
        for prefix in ["has_", "get_", "set_", "clear_"] {
            if let Some(other) = name.strip_prefix(prefix)
                && exists(other)
            {
                let text = format!("{noun} name cannot begin with `{prefix}` if `{other}` exists");
                self.name_issue(at, text);
                return;
            }
        }
        if let Some(other) = name.strip_suffix("_value")
            && exists(other)
        {
            let text = format!("{noun} name cannot end with `_value` if `{other}` exists");
            self.name_issue(at, text);
        }
    }
}
