/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::super::link::Found;
use super::super::names::{last_name, quote};
use super::super::option::Place as Owner;
use super::super::unit::MemberKind;
use super::field::Kind;
use super::image::{At, Side};
use super::{Comparison, place};
use crate::proto::Keyword;

const JSTYPE: &[i32] = &[6];
const JS_NAMES: [&str; 3] = ["JS_NORMAL", "JS_STRING", "JS_NUMBER"];
const UTF8_VALIDATION: i32 = 4;
const WIRE_RULES: &str = " See https://developers.google.com/protocol-buffers/docs/proto3#updating for wire compatibility rules.";
const WIRE_JSON_RULES: &str = " See https://developers.google.com/protocol-buffers/docs/proto3#updating for wire compatibility rules and https://developers.google.com/protocol-buffers/docs/proto3#json for JSON compatibility rules.";
const BYTES_TO_STRING: &str = " Note that while string and bytes are compatible if the data is valid UTF-8, there is no way to enforce that a bytes field is UTF-8, so these fields may be incompatible.";

#[derive(Clone, Copy)]
struct Pair {
    new: At,
    old: At,
    kind: Kind,
    old_kind: Kind,
}

fn js_type(side: &Side<'_>, field: At) -> &'static str {
    side.enum_option(field.unit, Owner::Member(field.at), JSTYPE)
        .and_then(|number| usize::try_from(number).ok())
        .and_then(|at| JS_NAMES.get(at))
        .unwrap_or(&"JS_NORMAL")
}

fn is_text(kind: Kind) -> bool {
    kind.is(Keyword::String) || kind.is(Keyword::Bytes)
}

impl Side<'_> {
    fn oneof_name(&self, field: At) -> Option<&str> {
        let oneof = self.member(field)?.oneof?;
        Some(&self.unit(field.unit)?.oneofs.get(oneof)?.name)
    }

    fn pseudo_range(&self, field: At, name: &str) -> Option<super::super::lines::Range> {
        let (unit, linked) = self.unit(field.unit).zip(self.linked(field.unit))?;
        let tokens = unit.tokens();
        let option = linked
            .options
            .named(tokens, Owner::Member(field.at), name)?;
        let span = option.path.span(tokens).join(option.value?.span(tokens));
        Some(unit.lines.range(span))
    }
}

impl Comparison<'_, '_> {
    fn changed(
        &mut self,
        rule: &'static str,
        (new, old): (At, At),
        range: Option<super::super::lines::Range>,
        text: &str,
    ) {
        let message = format!("{} {text}", self.new.side.field_text(new, true));
        self.add(rule, Some(place(new, range)), Some(old.unit), message);
    }

    pub(super) fn field(&mut self, new: At, old: At) {
        self.oneof(new, old);
        self.names(new, old);
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Some((kind, old_kind)) = new_side.kind(new).zip(old_side.kind(old)) else {
            return;
        };
        let pair = Pair {
            new,
            old,
            kind,
            old_kind,
        };
        self.cardinality(pair);
        self.same_type(pair);
        self.wire_type(pair);
        self.wire_json_type(pair);
        self.string_options(pair);
        self.defaults(pair);
        let (js, old_js) = (js_type(new_side, new), js_type(old_side, old));
        if self.on("FIELD_SAME_JSTYPE")
            && kind.is_long_integer()
            && old_kind.is_long_integer()
            && js != old_js
        {
            let range = new_side
                .exact_option_range(new.unit, Owner::Member(new.at), JSTYPE)
                .or_else(|| new_side.member_range(new));
            let text = format!("changed option \"jstype\" from \"{old_js}\" to \"{js}\".");
            self.changed("FIELD_SAME_JSTYPE", (new, old), range, &text);
        }
    }

    fn oneof(&mut self, new: At, old: At) {
        let rule = "FIELD_SAME_ONEOF";
        if !self.on(rule) {
            return;
        }
        let side = self.new.side;
        let text = match (self.old.side.oneof_name(old), side.oneof_name(new)) {
            (Some(old), Some(new)) if old != new => {
                format!("moved from oneof {} to oneof {}.", quote(old), quote(new))
            }
            (Some(_), None) => "moved from inside to outside a oneof.".to_owned(),
            (None, Some(_)) => "moved from outside to inside a oneof.".to_owned(),
            _ => return,
        };
        let range = side.member_range(new);
        if text.starts_with("moved from oneof") {
            let message = format!("{}q {text}", side.field_text(new, true));
            self.add(rule, Some(place(new, range)), Some(old.unit), message);
        } else {
            self.changed(rule, (new, old), range, &text);
        }
    }

    fn names(&mut self, new: At, old: At) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Some((member, old_member)) = new_side.member(new).zip(old_side.member(old)) else {
            return;
        };
        let is_extension = member.kind == MemberKind::Extension;
        let (name, old_name) = if is_extension {
            (&member.full_name, &old_member.full_name)
        } else {
            (&member.name, &old_member.name)
        };
        if self.on("FIELD_SAME_NAME") && name != old_name {
            let message = format!(
                "{} changed name from {} to {}.",
                new_side.field_text(new, false),
                quote(old_name),
                quote(name)
            );
            let place = place(new, new_side.member_name_range(new));
            self.add("FIELD_SAME_NAME", Some(place), Some(old.unit), message);
        }
        if self.on("FIELD_SAME_JSON_NAME")
            && !is_extension
            && let Some((name, old_name)) = new_side.json_name(new).zip(old_side.json_name(old))
            && name != old_name
        {
            let range = new_side
                .pseudo_range(new, "json_name")
                .or_else(|| new_side.member_range(new));
            let text = format!(
                "changed option \"json_name\" from {} to {}.",
                quote(&old_name),
                quote(&name)
            );
            self.changed("FIELD_SAME_JSON_NAME", (new, old), range, &text);
        }
    }

    fn cardinality(&mut self, pair: Pair) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Pair { new, old, .. } = pair;
        if new_side.is_map_entry_field(new) && old_side.is_map_entry_field(old) {
            return;
        }
        let found = new_side.cardinality(new, pair.kind);
        let Some((now, was)) = found.zip(old_side.cardinality(old, pair.old_kind)) else {
            return;
        };
        let rules = [
            ("FIELD_SAME_CARDINALITY", now == was),
            (
                "FIELD_WIRE_JSON_COMPATIBLE_CARDINALITY",
                now.json() == was.json(),
            ),
            (
                "FIELD_WIRE_COMPATIBLE_CARDINALITY",
                now.wire() == was.wire(),
            ),
        ];
        for (rule, is_same) in rules {
            if self.on(rule) && !is_same {
                let text = format!(
                    "changed cardinality from \"{}\" to \"{}\".",
                    was.name(),
                    now.name()
                );
                self.changed(rule, (new, old), new_side.member_range(new), &text);
            }
        }
    }

    fn kind_changed(&mut self, rule: &'static str, pair: Pair, extra: &str) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Pair { new, old, .. } = pair;
        let text = format!(
            "changed type from \"{}\" to \"{}\".{extra}",
            pair.old_kind.name(old_side.edition(old.unit)),
            pair.kind.name(new_side.edition(new.unit))
        );
        let range = new_side.member_type_range(new, pair.kind.is_named());
        self.changed(rule, (new, old), range, &text);
    }

    fn type_names(&self, pair: Pair) -> Option<(&str, &str)> {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let name = new_side.name_of(new_side.found(pair.new));
        name.zip(old_side.name_of(old_side.found(pair.old)))
    }

    fn type_name_changed(&mut self, rule: &'static str, pair: Pair) {
        let Some((name, old_name)) = self.type_names(pair).filter(|(new, old)| new != old) else {
            return;
        };
        let text = format!("changed type from {} to {}.", quote(old_name), quote(name));
        let range = self.new.side.member_type_range(pair.new, true);
        self.changed(rule, (pair.new, pair.old), range, &text);
    }

    fn same_type(&mut self, pair: Pair) {
        let rule = "FIELD_SAME_TYPE";
        if !self.on(rule) {
            return;
        }
        if pair.kind != pair.old_kind {
            self.kind_changed(rule, pair, "");
        } else if pair.kind.is_named() {
            self.type_name_changed(rule, pair);
        }
    }

    fn wire_type(&mut self, pair: Pair) {
        let rule = "FIELD_WIRE_COMPATIBLE_TYPE";
        if !self.on(rule) {
            return;
        }
        let Pair { kind, old_kind, .. } = pair;
        if kind.wire() == old_kind.wire() {
            self.compatible_name(rule, pair);
        } else if old_kind.is(Keyword::Bytes) && kind.is(Keyword::String) {
            self.kind_changed(rule, pair, &format!("{WIRE_RULES}{BYTES_TO_STRING}"));
        } else if !(old_kind.is(Keyword::String) && kind.is(Keyword::Bytes)) {
            self.kind_changed(rule, pair, WIRE_RULES);
        }
    }

    fn wire_json_type(&mut self, pair: Pair) {
        let rule = "FIELD_WIRE_JSON_COMPATIBLE_TYPE";
        if !self.on(rule) {
            return;
        }
        if pair.kind.json() == pair.old_kind.json() {
            self.compatible_name(rule, pair);
        } else {
            self.kind_changed(rule, pair, WIRE_JSON_RULES);
        }
    }

    fn compatible_name(&mut self, rule: &'static str, pair: Pair) {
        let is_same = || self.type_names(pair).is_none_or(|(new, old)| new == old);
        if !pair.kind.is_named()
            || is_same()
            || (pair.kind == Kind::Enum && self.is_enum_extended(pair))
        {
            return;
        }
        self.type_name_changed(rule, pair);
    }

    fn is_enum_extended(&self, pair: Pair) -> bool {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let (Found::Symbol(ty), Found::Symbol(old_ty)) =
            (new_side.found(pair.new), old_side.found(pair.old))
        else {
            return true;
        };
        let names = self.type_names(pair).unwrap_or_default();
        if last_name(names.0) != last_name(names.1) {
            return false;
        }
        let (ty, old_ty) = (Side::type_symbol(ty), Side::type_symbol(old_ty));
        let mut extended = self.extended.borrow_mut();
        *extended.entry((ty, old_ty)).or_insert_with(|| {
            let held: HashMap<&str, i128> = new_side
                .enum_values(ty)
                .map(|(number, name, _)| (name, number))
                .collect();
            let mut old_values = old_side.enum_values(old_ty);
            old_values.all(|(number, name, _)| held.get(name) == Some(&number))
        })
    }

    fn string_options(&mut self, pair: Pair) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Pair { new, old, .. } = pair;
        let are_entries = new_side.is_map_entry_field(new) && old_side.is_map_entry_field(old);
        if self.on("FIELD_SAME_CPP_STRING_TYPE")
            && !are_entries
            && is_text(pair.kind)
            && is_text(pair.old_kind)
        {
            let now = new_side.cpp_string_type(new);
            let was = old_side.cpp_string_type(old);
            if now != was && !(was == "STRING_PIECE" && now == "STRING") {
                let range = new_side
                    .cpp_string_range(new)
                    .or_else(|| new_side.member_range(new));
                let text = format!("changed C++ string type from \"{was}\" to \"{now}\".");
                self.changed("FIELD_SAME_CPP_STRING_TYPE", (new, old), range, &text);
            }
        }
        if !pair.kind.is(Keyword::String) || !pair.old_kind.is(Keyword::String) {
            return;
        }
        if self.on("FIELD_SAME_JAVA_UTF8_VALIDATION") {
            let now = new_side.java_validation(new);
            let was = old_side.java_validation(old);
            if now != was {
                let range = new_side
                    .java_validation_range(new)
                    .or_else(|| new_side.member_range(new));
                let text =
                    format!("changed Java string UTF8 validation from \"{was}\" to \"{now}\".");
                self.changed("FIELD_SAME_JAVA_UTF8_VALIDATION", (new, old), range, &text);
            }
        }
        if self.on("FIELD_SAME_UTF8_VALIDATION") {
            let now = new_side.utf8_validation(new);
            let was = old_side.utf8_validation(old);
            if now != was {
                let range = new_side
                    .field_feature_range(new, UTF8_VALIDATION)
                    .or_else(|| new_side.member_range(new));
                let text = format!("changed UTF8 validation from {was} to {now}.");
                self.changed("FIELD_SAME_UTF8_VALIDATION", (new, old), range, &text);
            }
        }
    }

    fn defaults(&mut self, pair: Pair) {
        if !self.on("FIELD_SAME_DEFAULT") {
            return;
        }
        let (new_side, old_side) = (self.new.side, self.old.side);
        let Pair { new, old, .. } = pair;
        let now = new_side.default(new, pair.kind);
        let Some((now, was)) = now.zip(old_side.default(old, pair.old_kind)) else {
            return;
        };
        if (now.is_zero() && was.is_zero()) || was.same(&now) {
            return;
        }
        let range = new_side
            .pseudo_range(new, "default")
            .or_else(|| new_side.member_range(new));
        let text = format!(
            "changed default value from {} to {}.",
            was.text(),
            now.text()
        );
        self.changed("FIELD_SAME_DEFAULT", (new, old), range, &text);
    }
}
