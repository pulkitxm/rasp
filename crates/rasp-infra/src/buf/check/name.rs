/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::locate::{SERVICE, extend, index};
use super::super::names::{lower_snake_case, pascal_case, quote, upper_snake_case};
use super::super::option::Place;
use super::super::unit::{MemberKind, integer_of};
use super::{Analysis, Checker};
use crate::limit;
use crate::proto::tree::Def;

impl<'p, 'a> Checker<'p, 'a> {
    pub(super) fn names(&mut self, file: &Analysis<'p, 'a>) {
        let unit = file.unit;
        for (at, ty) in unit.types.iter().enumerate() {
            if limit::step() {
                return;
            }
            let Some(route) = file.locations.types.get(at) else {
                continue;
            };
            if ty.map_field.is_some() || route.is_empty() {
                continue;
            }
            if ty.is_enum {
                self.enumeration(file, at, route);
            } else {
                let rule = "MESSAGE_PASCAL_CASE";
                self.pascal(file, rule, "Message", &ty.name, route);
            }
        }
        for (at, member) in unit.members.iter().enumerate() {
            if limit::step() {
                return;
            }
            let Some(route) = file.locations.members.get(at) else {
                continue;
            };
            if member.def.is_some() && !route.is_empty() && member.kind != MemberKind::EnumValue {
                self.field(file, at, route);
            }
        }
        for (at, oneof) in unit.oneofs.iter().enumerate() {
            let Some(route) = file.locations.oneofs.get(at) else {
                continue;
            };
            let expected = lower_snake_case(&oneof.name);
            if self.on("ONEOF_LOWER_SNAKE_CASE") && oneof.name != expected && !route.is_empty() {
                let (name, expected) = (quote(&oneof.name), quote(&expected));
                self.named(
                    file,
                    "ONEOF_LOWER_SNAKE_CASE",
                    route,
                    format!("Oneof name {name} should be lower_snake_case, such as {expected}."),
                );
            }
        }
        for (at, service) in unit.services.iter().enumerate() {
            let route = [SERVICE, index(at)];
            self.pascal(
                file,
                "SERVICE_PASCAL_CASE",
                "Service",
                &service.name,
                &route,
            );
            let suffix = &self.lint.service_suffix;
            if self.on("SERVICE_SUFFIX") && !service.name.ends_with(suffix) {
                let (name, suffix) = (quote(&service.name), quote(suffix));
                let text = format!("Service name {name} should be suffixed with {suffix}.");
                self.named(file, "SERVICE_SUFFIX", &route, text);
            }
            for (at, method) in service.methods.iter().enumerate() {
                if let Some(method) = unit.methods.get(*method) {
                    let route = extend(&route, &[2, index(at)]);
                    self.pascal(file, "RPC_PASCAL_CASE", "RPC", &method.name, &route);
                }
            }
        }
    }

    fn pascal(
        &mut self,
        file: &Analysis<'p, 'a>,
        rule: &'static str,
        noun: &str,
        name: &str,
        route: &[i32],
    ) {
        let expected = pascal_case(name);
        if self.on(rule) && name != expected {
            let (name, expected) = (quote(name), quote(&expected));
            let text = format!("{noun} name {name} should be PascalCase, such as {expected}.");
            self.named(file, rule, route, text);
        }
    }

    fn field(&mut self, file: &Analysis<'p, 'a>, at: usize, route: &[i32]) {
        let Some(member) = file.unit.members.get(at) else {
            return;
        };
        let name = quote(&member.name);
        let expected = lower_snake_case(&member.name);
        if self.on("FIELD_LOWER_SNAKE_CASE") && member.name != expected {
            let expected = quote(&expected);
            let text = format!("Field name {name} should be lower_snake_case, such as {expected}.");
            self.named(file, "FIELD_LOWER_SNAKE_CASE", route, text);
        }
        if self.on("FIELD_NO_DESCRIPTOR")
            && member.name.trim_matches('_').to_lowercase() == "descriptor"
        {
            let text = format!(
                "Field name {name} cannot be any capitalization of \"descriptor\" with any number of prefix or suffix underscores."
            );
            self.named(file, "FIELD_NO_DESCRIPTOR", route, text);
        }
        if self.on("FIELD_NOT_REQUIRED") && file.features.is_required(file.unit, at) {
            let text = format!("Field named {name} should not be required.");
            self.named(file, "FIELD_NOT_REQUIRED", route, text);
        }
    }

    fn enumeration(&mut self, file: &Analysis<'p, 'a>, at: usize, route: &[i32]) {
        let unit = file.unit;
        let Some(ty) = unit.types.get(at) else {
            return;
        };
        self.pascal(file, "ENUM_PASCAL_CASE", "Enum", &ty.name, route);
        if self.on("ENUM_NO_ALLOW_ALIAS")
            && file
                .linked
                .options
                .sets(unit.tokens(), Place::Type(at), "allow_alias")
        {
            let name = quote(&ty.name);
            let text = format!("Enum option \"allow_alias\" on enum {name} must be false.");
            let at = extend(route, &[3, 2]);
            self.add(file, "ENUM_NO_ALLOW_ALIAS", Some(&at), text);
        }
        let number =
            |def: Option<&Def>| integer_of(unit.tokens(), def.and_then(|def| def.value.as_ref())?);
        let prefix = format!("{}_", upper_snake_case(&ty.name));
        for (at, value) in ty.members.iter().enumerate() {
            if limit::step() {
                return;
            }
            let Some(value) = unit.members.get(*value) else {
                continue;
            };
            let route = extend(route, &[2, index(at)]);
            let name = quote(&value.name);
            let number = number(value.def);
            if self.on("ENUM_FIRST_VALUE_ZERO") && at == 0 && number.is_some_and(|n| n != 0) {
                let text = format!("First enum value {name} should have a numeric value of 0");
                let at = extend(&route, &[2]);
                self.add(file, "ENUM_FIRST_VALUE_ZERO", Some(&at), text);
            }
            if self.on("ENUM_VALUE_PREFIX") && !value.name.starts_with(&prefix) {
                let prefix = quote(&prefix);
                let text = format!("Enum value name {name} should be prefixed with {prefix}.");
                self.named(file, "ENUM_VALUE_PREFIX", &route, text);
            }
            let expected = upper_snake_case(&value.name);
            if self.on("ENUM_VALUE_UPPER_SNAKE_CASE") && value.name != expected {
                let expected = quote(&expected);
                let text = format!(
                    "Enum value name {name} should be UPPER_SNAKE_CASE, such as {expected}."
                );
                self.named(file, "ENUM_VALUE_UPPER_SNAKE_CASE", &route, text);
            }
            let suffix = &self.lint.zero_suffix;
            if self.on("ENUM_ZERO_VALUE_SUFFIX")
                && number == Some(0)
                && !value.name.ends_with(suffix)
            {
                let suffix = quote(suffix);
                let text = format!("Enum zero value name {name} should be suffixed with {suffix}.");
                self.named(file, "ENUM_ZERO_VALUE_SUFFIX", &route, text);
            }
        }
    }
}
