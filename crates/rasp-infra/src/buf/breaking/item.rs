/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, BTreeSet};

use super::super::eval::Item;
use super::super::names::quote;
use super::super::option::Place as Owner;
use super::super::unit::Edition;
use super::image::{At, Side};
use super::range::Reserved;
use super::{Comparison, Place, place};
use crate::limit;
use crate::proto::Keyword;

const MANY_NAMES: usize = 100;
const ENUM_TYPE: i32 = 2;
const JSON_FORMAT: i32 = 6;
const JSON_NAME: &[i32] = &[998, 1];
const TEXTS: &[(&str, &str, i32)] = &[
    ("FILE_SAME_CSHARP_NAMESPACE", "csharp_namespace", 37),
    ("FILE_SAME_GO_PACKAGE", "go_package", 11),
    ("FILE_SAME_JAVA_OUTER_CLASSNAME", "java_outer_classname", 8),
    ("FILE_SAME_JAVA_PACKAGE", "java_package", 1),
    ("FILE_SAME_OBJC_CLASS_PREFIX", "objc_class_prefix", 36),
    ("FILE_SAME_PHP_CLASS_PREFIX", "php_class_prefix", 40),
    (
        "FILE_SAME_PHP_METADATA_NAMESPACE",
        "php_metadata_namespace",
        44,
    ),
    ("FILE_SAME_PHP_NAMESPACE", "php_namespace", 41),
    ("FILE_SAME_RUBY_PACKAGE", "ruby_package", 45),
    ("FILE_SAME_SWIFT_PREFIX", "swift_prefix", 39),
];
const FLAGS: &[(&str, &str, i32, bool)] = &[
    ("FILE_SAME_CC_ENABLE_ARENAS", "cc_enable_arenas", 31, true),
    (
        "FILE_SAME_CC_GENERIC_SERVICES",
        "cc_generic_services",
        16,
        false,
    ),
    (
        "FILE_SAME_JAVA_GENERIC_SERVICES",
        "java_generic_services",
        17,
        false,
    ),
    (
        "FILE_SAME_JAVA_MULTIPLE_FILES",
        "java_multiple_files",
        10,
        false,
    ),
    (
        "FILE_SAME_PY_GENERIC_SERVICES",
        "py_generic_services",
        18,
        false,
    ),
];
const OPTIMIZE_FOR: i32 = 9;
const OPTIMIZE_NAMES: [&str; 3] = ["SPEED", "CODE_SIZE", "LITE_RUNTIME"];

type Values<'i> = BTreeMap<i128, BTreeMap<&'i str, At>>;

fn syntax(edition: Edition) -> &'static str {
    match edition {
        Edition::Proto2 => "proto2",
        Edition::Proto3 => "proto3",
        _ => "editions",
    }
}

fn optimize_for(side: &Side<'_>, unit: usize) -> &'static str {
    side.enum_option(unit, Owner::File, &[OPTIMIZE_FOR])
        .and_then(|number| usize::try_from(number - 1).ok())
        .and_then(|at| OPTIMIZE_NAMES.get(at))
        .unwrap_or(&"SPEED")
}

fn by_number<'i>(side: &'i Side<'_>, ty: At) -> Values<'i> {
    let mut output = Values::new();
    for (number, name, at) in side.enum_values(ty) {
        output.entry(number).or_default().insert(name, at);
    }
    output
}

fn quoted<'n>(names: impl ExactSizeIterator<Item = &'n &'n str>) -> String {
    let more = names.len().saturating_sub(MANY_NAMES);
    let names: Vec<String> = names.take(MANY_NAMES).map(|name| quote(name)).collect();
    let names = names.join(", ");
    if more == 0 {
        names
    } else {
        format!("{names} and {more} more")
    }
}

fn plural(is_plural: bool) -> &'static str {
    if is_plural { "s" } else { "" }
}

fn json_value_name(side: &Side<'_>, value: At, name: &str) -> (String, bool) {
    match side.option(value.unit, Owner::Member(value.at), JSON_NAME) {
        Some(Item::Text(text)) => (String::from_utf8_lossy(text).into_owned(), true),
        _ => (name.to_owned(), false),
    }
}

impl Comparison<'_, '_> {
    fn file_value(
        &mut self,
        rule: &'static str,
        name: &str,
        [new, old]: [&str; 2],
        [place, old_place]: [Place; 2],
    ) {
        if new == old {
            return;
        }
        let message = format!("File {name} changed from {} to {}.", quote(old), quote(new));
        let old_unit = old_place.range.map(|_| old_place.unit);
        self.add(rule, Some(place), old_unit, message);
    }

    pub(super) fn file(&mut self, unit: usize, old: usize) {
        self.deleted_names(unit, old);
        let (new_side, old_side) = (self.new.side, self.old.side);
        let (Some(new_unit), Some(old_unit)) = (new_side.unit(unit), old_side.unit(old)) else {
            return;
        };
        let options = |number: i32| {
            let range = |side: &Side<'_>, unit| Place {
                unit,
                range: side.exact_option_range(unit, Owner::File, &[number]),
            };
            [range(new_side, unit), range(old_side, old)]
        };
        for (rule, name, number) in TEXTS {
            if self.on(rule) {
                let route = [*number];
                let new = new_side.text_option(unit, &route);
                let old = old_side.text_option(old, &route);
                let name = format!("option \"{name}\"");
                self.file_value(rule, &name, [&new, &old], options(*number));
            }
        }
        for (rule, name, number, default) in FLAGS {
            if self.on(rule) {
                let route = [*number];
                let value = |side: &Side<'_>, unit| {
                    side.flag_option(unit, Owner::File, &route, *default)
                        .to_string()
                };
                let (new, old) = (value(new_side, unit), value(old_side, old));
                let name = format!("option \"{name}\"");
                self.file_value(rule, &name, [&new, &old], options(*number));
            }
        }
        if self.on("FILE_SAME_OPTIMIZE_FOR") {
            let values = [optimize_for(new_side, unit), optimize_for(old_side, old)];
            let name = "option \"optimize_for\"";
            let places = options(OPTIMIZE_FOR);
            self.file_value("FILE_SAME_OPTIMIZE_FOR", name, values, places);
        }
        let route = |number: i32| {
            let range = |side: &Side<'_>, unit| Place {
                unit,
                range: side.route(unit, &[number]),
            };
            [range(new_side, unit), range(old_side, old)]
        };
        if self.on("FILE_SAME_SYNTAX") {
            let values = [syntax(new_unit.edition), syntax(old_unit.edition)];
            self.file_value("FILE_SAME_SYNTAX", "syntax", values, route(12));
        }
        if self.on("FILE_SAME_PACKAGE") {
            let values = [new_unit.package.as_str(), old_unit.package.as_str()];
            self.file_value("FILE_SAME_PACKAGE", "package", values, route(2));
        }
    }

    fn feature_place(&self, ty: At, number: i32) -> Place {
        let side = self.new.side;
        let range = side.type_feature_range(ty, number);
        place(ty, range.or_else(|| side.type_range(ty)))
    }

    fn json_format(&mut self, rule: &'static str, noun: &str, ty: At, old: At) {
        let (new_format, old_format) = (
            self.new.side.json_format(ty),
            self.old.side.json_format(old),
        );
        if self.on(rule) && old_format == "ALLOW" && new_format != "ALLOW" {
            let name = quote(self.new.side.ty(ty).map_or("", |ty| &ty.name));
            let message = format!(
                "{noun} {name} JSON format support changed from {old_format} to {new_format}."
            );
            let place = self.feature_place(ty, JSON_FORMAT);
            self.add(rule, Some(place), Some(old.unit), message);
        }
    }

    pub(super) fn enumeration(&mut self, ty: At, old: At) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let name = quote(new_side.ty(ty).map_or("", |ty| &ty.name));
        let (is_closed, was_closed) = (new_side.is_closed(ty), old_side.is_closed(old));
        if self.on("ENUM_SAME_TYPE") && is_closed != was_closed {
            let state = |closed| if closed { "closed" } else { "open" };
            let message = format!(
                "Enum {name} changed from {} to {}.",
                state(was_closed),
                state(is_closed)
            );
            let place = self.feature_place(ty, ENUM_TYPE);
            self.add("ENUM_SAME_TYPE", Some(place), Some(old.unit), message);
        }
        self.json_format("ENUM_SAME_JSON_FORMAT", "Enum", ty, old);
        if self.on("RESERVED_ENUM_NO_DELETE") {
            self.ranges("RESERVED_ENUM_NO_DELETE", ty, old);
            self.reserved_names("RESERVED_ENUM_NO_DELETE", ty, old, "enum");
        }
        let (values, old_values) = (by_number(new_side, ty), by_number(old_side, old));
        let reserved = new_side.reserved(ty);
        for (number, old_names) in &old_values {
            if limit::step() {
                return;
            }
            match values.get(number) {
                Some(names) => self.value_names(&name, *number, names, old_names),
                None => self.value_deleted([ty, old], &name, *number, old_names, &reserved),
            }
        }
        if self.on("ENUM_VALUE_SAME_JSON_NAME") {
            self.value_json_names(ty, old, &name);
        }
    }

    fn value_deleted(
        &mut self,
        [ty, old]: [At; 2],
        name: &str,
        number: i128,
        old_names: &BTreeMap<&str, At>,
        reserved: &Reserved,
    ) {
        let by_name = old_names.keys().all(|name| reserved.names(name));
        let names = format!(
            " without reserving the name{} {}",
            plural(old_names.len() > 1),
            quoted(old_names.keys())
        );
        let rules = [
            ("ENUM_VALUE_NO_DELETE", false, String::new()),
            ("ENUM_VALUE_NO_DELETE_UNLESS_NAME_RESERVED", by_name, names),
            (
                "ENUM_VALUE_NO_DELETE_UNLESS_NUMBER_RESERVED",
                reserved.has(number),
                format!(" without reserving the number \"{number}\""),
            ),
        ];
        for (rule, is_allowed, suffix) in rules {
            if self.on(rule) && !is_allowed {
                let message = format!(
                    "Previously present enum value \"{number}\" on enum {name} was deleted{suffix}."
                );
                let place = place(ty, self.new.side.type_range(ty));
                self.add(rule, Some(place), Some(old.unit), message);
            }
        }
    }

    fn value_names(
        &mut self,
        owner: &str,
        number: i128,
        names: &BTreeMap<&str, At>,
        old_names: &BTreeMap<&str, At>,
    ) {
        let rule = "ENUM_VALUE_SAME_NAME";
        if !self.on(rule) || old_names.keys().all(|name| names.contains_key(name)) {
            return;
        }
        let message = format!(
            "Enum value \"{number}\" on enum {owner} changed name{} from {} to {}.",
            plural(old_names.len() > 1 && names.len() > 1),
            quoted(old_names.keys()),
            quoted(names.keys())
        );
        for (name, at) in names {
            let place = place(*at, self.new.side.value_number_range(*at));
            let old = old_names.get(name).map(|old| old.unit);
            self.add(rule, Some(place), old, message.clone());
        }
    }

    fn value_json_names(&mut self, ty: At, old: At, owner: &str) {
        let first = |side: &Side<'_>, ty| {
            let mut output: BTreeMap<i128, (String, At)> = BTreeMap::new();
            for (number, name, at) in side.enum_values(ty) {
                output.entry(number).or_insert((name.to_owned(), at));
            }
            output
        };
        let values = first(self.new.side, ty);
        for (number, (old_name, old_at)) in first(self.old.side, old) {
            let Some((name, at)) = values.get(&number) else {
                continue;
            };
            let (old_name, was_set) = json_value_name(self.old.side, old_at, &old_name);
            let (name, is_set) = json_value_name(self.new.side, *at, name);
            if name == old_name || (!was_set && !is_set) {
                continue;
            }
            let message = format!(
                "Enum value \"{number}\" on enum {owner} changed JSON name from {} to {}.",
                quote(&old_name),
                quote(&name)
            );
            let side = self.new.side;
            let range = side
                .option_range(at.unit, Owner::Member(at.at), &[998])
                .or_else(|| side.member_range(*at));
            let place = place(*at, range);
            let rule = "ENUM_VALUE_SAME_JSON_NAME";
            self.add(rule, Some(place), Some(old_at.unit), message);
        }
    }

    pub(super) fn message(&mut self, ty: At, old: At) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        if self.on("EXTENSION_MESSAGE_NO_DELETE") {
            self.ranges("EXTENSION_MESSAGE_NO_DELETE", ty, old);
        }
        if self.on("RESERVED_MESSAGE_NO_DELETE") {
            self.ranges("RESERVED_MESSAGE_NO_DELETE", ty, old);
            self.reserved_names("RESERVED_MESSAGE_NO_DELETE", ty, old, "message");
        }
        self.json_format("MESSAGE_SAME_JSON_FORMAT", "Message", ty, old);
        self.accessor(ty, old);
        self.oneofs(ty, old);
        let (fields, old_fields) = (new_side.fields(ty), old_side.fields(old));
        self.required(ty, old, [&fields, &old_fields]);
        let reserved = new_side.reserved(ty);
        for (number, old_field) in &old_fields {
            if limit::step() {
                return;
            }
            match fields.get(number) {
                Some(field) => self.field(*field, *old_field),
                None => self.field_deleted([ty, old], *number, *old_field, &reserved),
            }
        }
    }

    fn accessor(&mut self, ty: At, old: At) {
        let rule = "MESSAGE_NO_REMOVE_STANDARD_DESCRIPTOR_ACCESSOR";
        let value =
            |side: &Side<'_>, ty: At| side.flag_option(ty.unit, Owner::Type(ty.at), &[2], false);
        if self.on(rule) && value(self.new.side, ty) && !value(self.old.side, old) {
            let range = |side: &Side<'_>, ty: At| {
                side.exact_option_range(ty.unit, Owner::Type(ty.at), &[2])
            };
            let message = "Message option \"no_standard_descriptor_accessor\" changed from \"false\" to \"true\".";
            let old = range(self.old.side, old).map(|_| old.unit);
            let place = place(ty, range(self.new.side, ty));
            self.add(rule, Some(place), old, message.to_owned());
        }
    }

    fn oneofs(&mut self, ty: At, old: At) {
        if !self.on("ONEOF_NO_DELETE") {
            return;
        }
        let names = |side: &Side<'_>, ty: At| {
            let oneofs = side.ty(ty).into_iter().flat_map(|ty| &ty.oneofs);
            let unit = side.unit(ty.unit);
            let names = oneofs.filter_map(|at| Some(unit?.oneofs.get(*at)?.name.clone()));
            names.collect::<BTreeSet<String>>()
        };
        let held = names(self.new.side, ty);
        for name in names(self.old.side, old) {
            if held.contains(&name) || self.has_synthetic(ty, &name) {
                continue;
            }
            let message = format!(
                "Previously present oneof {} on message {} was deleted.",
                quote(&name),
                quote(self.new.side.ty(ty).map_or("", |ty| &ty.name))
            );
            let place = place(ty, self.new.side.type_range(ty));
            self.add("ONEOF_NO_DELETE", Some(place), Some(old.unit), message);
        }
    }

    fn has_synthetic(&self, ty: At, name: &str) -> bool {
        let side = self.new.side;
        let Some(field) = name.strip_prefix('_') else {
            return false;
        };
        let found = side.unit(ty.unit).and_then(|unit| unit.named(ty.at, field));
        side.edition(ty.unit) == Edition::Proto3
            && found.is_some_and(|at| side.has_label(ty.sibling(at), Keyword::Optional))
    }

    fn required(&mut self, ty: At, old: At, [fields, old_fields]: [&BTreeMap<i128, At>; 2]) {
        let rule = "MESSAGE_SAME_REQUIRED_FIELDS";
        if !self.on(rule) {
            return;
        }
        let (new_side, old_side) = (self.new.side, self.old.side);
        let is_required = |side: &Side<'_>, fields: &BTreeMap<i128, At>, number| {
            let field = fields.get(number);
            field.is_some_and(|field| side.is_marked_required(*field))
        };
        let text = |name: &str, number: &i128, change: &str| {
            let name = quote(name);
            format!(
                "Message {name} had required field \"{number}\" {change}. Required fields must always be sent, so if one side does not know about the required field, this will result in a breakage."
            )
        };
        for number in old_fields.keys() {
            if is_required(old_side, old_fields, number) && !is_required(new_side, fields, number) {
                let name = old_side.ty(old).map_or("", |ty| &ty.name);
                let message = text(name, number, "deleted");
                let place = place(ty, new_side.type_range(ty));
                self.add(rule, Some(place), Some(old.unit), message);
            }
        }
        for (number, field) in fields {
            if is_required(new_side, fields, number) && !is_required(old_side, old_fields, number) {
                let name = new_side.ty(ty).map_or("", |ty| &ty.name);
                let place = place(*field, new_side.member_range(*field));
                self.add(rule, Some(place), None, text(name, number, "added"));
            }
        }
    }

    fn field_deleted(
        &mut self,
        [ty, old]: [At; 2],
        number: i128,
        old_field: At,
        reserved: &Reserved,
    ) {
        let old_side = self.old.side;
        let name = old_side
            .member(old_field)
            .map_or("", |field| field.name.as_str());
        let rules = [
            ("FIELD_NO_DELETE", false, String::new()),
            (
                "FIELD_NO_DELETE_UNLESS_NAME_RESERVED",
                reserved.names(name),
                format!(" without reserving the name {}", quote(name)),
            ),
            (
                "FIELD_NO_DELETE_UNLESS_NUMBER_RESERVED",
                reserved.has(number),
                format!(" without reserving the number \"{number}\""),
            ),
        ];
        for (rule, is_allowed, suffix) in rules {
            if self.on(rule) && !is_allowed {
                let field = old_side.field_text(old_field, true);
                let field = field.strip_prefix('F').unwrap_or(&field);
                let message = format!("Previously present f{field} was deleted{suffix}.");
                let place = place(ty, self.new.side.type_range(ty));
                self.add(rule, Some(place), Some(old.unit), message);
            }
        }
    }
}
