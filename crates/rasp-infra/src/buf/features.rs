/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::option::{OptionUse, Place};
use super::unit::{Edition, MemberKind, Unit, canonical, integer_of};
use crate::proto::Tokens;
use crate::proto::tree::{Def, Expr, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Feature {
    Encoding,
    Presence,
    EnumType,
    Json,
    Packed,
    Utf8,
    Naming,
    Limits,
}

#[derive(Debug, Default)]
pub(super) struct Features<'a> {
    values: HashMap<(Place, Feature), &'a str>,
}

const NUMBERED: [(&str, &[&str]); 9] = [
    (
        "field_presence",
        &["", "EXPLICIT", "IMPLICIT", "LEGACY_REQUIRED"],
    ),
    ("enum_type", &["", "OPEN", "CLOSED"]),
    ("repeated_field_encoding", &["", "PACKED", "EXPANDED"]),
    ("utf8_validation", &["", "", "VERIFY", "NONE"]),
    ("message_encoding", &["", "LENGTH_PREFIXED", "DELIMITED"]),
    ("json_format", &["", "ALLOW", "LEGACY_BEST_EFFORT"]),
    (
        "enforce_naming_style",
        &["", "STYLE2024", "STYLE_LEGACY", "STYLE2026"],
    ),
    (
        "default_symbol_visibility",
        &["", "EXPORT_ALL", "EXPORT_TOP_LEVEL", "LOCAL_ALL", "STRICT"],
    ),
    (
        "enforce_proto_limits",
        &["", "LEGACY_NO_EXPLICIT_LIMITS", "PROTO_LIMITS2026"],
    ),
];

fn named<'a>(tokens: &Tokens<'a>, name: &str, value: &Expr) -> Option<&'a str> {
    if matches!(value, Expr::Path(_)) {
        return Some(tokens.slice(value.span(tokens)));
    }
    let number = usize::try_from(integer_of(tokens, value)?).ok()?;
    let (_, names) = NUMBERED.iter().find(|(feature, _)| *feature == name)?;
    names.get(number).copied()
}

fn unwrapped(path: &str) -> String {
    let Some((extension, rest)) = path.strip_prefix('(').and_then(|path| path.split_once(')'))
    else {
        return path.to_owned();
    };
    let full_name = extension.strip_prefix('.').unwrap_or(extension);
    let name = full_name
        .strip_prefix("google.protobuf.")
        .and_then(|name| name.strip_suffix("Options.features"));
    if name.is_some_and(|name| !name.contains('.')) {
        format!("features{rest}")
    } else {
        path.to_owned()
    }
}

fn feature_of(name: &str) -> &str {
    name.strip_prefix('(')
        .and_then(|name| name.strip_suffix(')'))
        .map(|name| name.strip_prefix('.').unwrap_or(name))
        .and_then(|name| name.strip_prefix("google.protobuf.FeatureSet."))
        .unwrap_or(name)
}

fn key_of(tokens: &Tokens<'_>, key: &Expr) -> Option<String> {
    let (key, bracketed) = match key {
        Expr::Array(array) if array.elements.len() == 1 => (&array.elements.first()?.value, true),
        key => (key, false),
    };
    let Expr::Path(path) = key else { return None };
    let name = canonical(tokens, *path);
    if bracketed {
        name.strip_prefix("google.protobuf.FeatureSet.")
            .map(str::to_owned)
    } else {
        Some(name)
    }
}

fn each<'a>(
    tokens: &Tokens<'a>,
    path: Path,
    value: Option<&Expr>,
    mut set: impl FnMut(&str, &'a str),
) {
    let path = unwrapped(&canonical(tokens, path));
    let Some(value) = value else { return };
    if let Some(name) = path.strip_prefix("features.") {
        let feature = feature_of(name);
        if let Some(value) = named(tokens, feature, value) {
            set(feature, value);
        }
    } else if path == "features"
        && let Expr::Dict(dict) = value
    {
        for field in &dict.fields {
            if let (Some(key), Some(value)) = (&field.value.key, &field.value.value)
                && let Some(name) = key_of(tokens, key)
                && let Some(value) = named(tokens, &name, value)
            {
                set(&name, value);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Visibility {
    ExportAll,
    ExportTop,
    LocalAll,
    Strict,
}

impl Visibility {
    pub(super) fn of(tokens: &Tokens<'_>, edition: Edition, options: &[&Def]) -> Self {
        let default = match edition {
            Edition::Proto2 | Edition::Proto3 | Edition::Edition2023 => Self::ExportAll,
            Edition::Edition2024 => Self::ExportTop,
            Edition::Edition2026 => Self::Strict,
        };
        let mut found = None;
        for option in options {
            let Some(path) = option.name else { continue };
            each(tokens, path, option.value.as_ref(), |name, value| {
                if name == "default_symbol_visibility" {
                    found = found.or(Some(match value {
                        "EXPORT_TOP_LEVEL" => Self::ExportTop,
                        "LOCAL_ALL" => Self::LocalAll,
                        "STRICT" => Self::Strict,
                        _ => Self::ExportAll,
                    }));
                }
            });
        }
        found.unwrap_or(default)
    }

    pub(super) fn is_local(self) -> bool {
        matches!(self, Self::LocalAll | Self::Strict)
    }
}

impl<'a> Features<'a> {
    pub(super) fn new(unit: &Unit<'a>, options: &[OptionUse<'a>]) -> Self {
        let mut features = Self::default();
        let tokens = unit.tokens();
        for option in options {
            each(tokens, option.path, option.value, |name, value| {
                features.set(option.place, name, value);
            });
        }
        features
    }

    fn set(&mut self, place: Place, name: &str, value: &'a str) {
        let feature = match name {
            "message_encoding" => Feature::Encoding,
            "field_presence" => Feature::Presence,
            "enum_type" => Feature::EnumType,
            "json_format" => Feature::Json,
            "repeated_field_encoding" => Feature::Packed,
            "utf8_validation" => Feature::Utf8,
            "enforce_naming_style" => Feature::Naming,
            "enforce_proto_limits" => Feature::Limits,
            _ => return,
        };
        self.values.entry((place, feature)).or_insert(value);
    }

    pub(super) fn own(&self, place: Place, feature: Feature) -> Option<&'a str> {
        self.values.get(&(place, feature)).copied()
    }

    pub(super) fn inherited(
        &self,
        unit: &Unit<'_>,
        ty: Option<usize>,
        feature: Feature,
    ) -> Option<&'a str> {
        if self.values.is_empty() {
            return None;
        }
        let mut parent = ty;
        while let Some(at) = parent {
            if let Some(value) = self.own(Place::Type(at), feature) {
                return Some(value);
            }
            parent = unit.types.get(at).and_then(|ty| ty.parent);
        }
        self.own(Place::File, feature)
    }

    pub(super) fn of_member(
        &self,
        unit: &Unit<'_>,
        at: usize,
        feature: Feature,
    ) -> Option<&'a str> {
        let member = unit.members.get(at)?;
        self.own(Place::Member(at), feature)
            .or_else(|| self.own(Place::Oneof(member.oneof?), feature))
            .or_else(|| self.inherited(unit, member.parent, feature))
    }

    pub(super) fn is_implicit(&self, unit: &Unit<'_>, at: usize) -> bool {
        self.of_member(unit, at, Feature::Presence) == Some("IMPLICIT")
    }

    pub(super) fn is_implicit_in(&self, unit: &Unit<'_>, ty: usize) -> bool {
        self.inherited(unit, Some(ty), Feature::Presence) == Some("IMPLICIT")
    }

    pub(super) fn is_closed(&self, unit: &Unit<'_>, at: usize) -> bool {
        match unit.edition {
            Edition::Proto2 => true,
            Edition::Proto3 => false,
            _ => self.inherited(unit, Some(at), Feature::EnumType) == Some("CLOSED"),
        }
    }

    pub(super) fn is_json_strict(&self, unit: &Unit<'_>, at: usize) -> bool {
        self.inherited(unit, Some(at), Feature::Json)
            .map_or(unit.edition != Edition::Proto2, |format| format == "ALLOW")
    }

    pub(super) fn is_unicode(&self, unit: &Unit<'_>, at: usize) -> bool {
        match unit.edition {
            Edition::Proto2 => false,
            Edition::Proto3 => true,
            _ => {
                let parent = unit.members.get(at).and_then(|member| member.parent);
                let entry = parent.and_then(|parent| unit.types.get(parent));
                let at = entry.and_then(|entry| entry.map_field).unwrap_or(at);
                let own = self.of_member(unit, at, Feature::Utf8);
                own.is_none_or(|validation| validation == "VERIFY")
            }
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
            }) || self.own(Place::Member(at), Feature::Presence) == Some("LEGACY_REQUIRED"))
    }

    pub(super) fn is_delimited(&self, unit: &Unit<'_>, at: usize) -> bool {
        let Some(member) = unit.members.get(at) else {
            return false;
        };
        member.group
            || (member.def.is_some()
                && member.entry.is_none()
                && self.of_member(unit, at, Feature::Encoding) == Some("DELIMITED"))
    }
}
