/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::locate::{SERVICE, extend, index};
use super::super::names::quote;
use super::super::suppress::MARK;
use super::super::unit::MemberKind;
use super::{Analysis, Checker};
use crate::limit;

fn is_documented(comment: &str) -> bool {
    comment
        .split('\n')
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with(MARK))
}

impl<'p, 'a> Checker<'p, 'a> {
    fn comment(
        &mut self,
        file: &Analysis<'p, 'a>,
        rule: &'static str,
        noun: &str,
        name: &str,
        route: &[i32],
    ) {
        if route.is_empty() || !self.on(rule) || file.locations.get(route).is_none() {
            return;
        }
        if !is_documented(&file.locations.comment(file.unit.tokens(), route)) {
            let name = quote(name);
            let text = format!("{noun} {name} should have a non-empty comment for documentation.");
            self.add(file, rule, Some(route), text);
        }
    }

    pub(super) fn comments(&mut self, file: &Analysis<'p, 'a>) {
        let unit = file.unit;
        for (ty, route) in unit.types.iter().zip(&file.locations.types) {
            if limit::step() {
                return;
            }
            if ty.map_field.is_some() {
                continue;
            }
            let (rule, noun) = if ty.is_enum {
                ("COMMENT_ENUM", "Enum")
            } else {
                ("COMMENT_MESSAGE", "Message")
            };
            self.comment(file, rule, noun, &ty.name, route);
        }
        for (member, route) in unit.members.iter().zip(&file.locations.members) {
            if limit::step() {
                return;
            }
            if member.group || member.def.is_none() {
                continue;
            }
            let (rule, noun) = if member.kind == MemberKind::EnumValue {
                ("COMMENT_ENUM_VALUE", "Enum value")
            } else {
                ("COMMENT_FIELD", "Field")
            };
            self.comment(file, rule, noun, &member.name, route);
        }
        for (oneof, route) in unit.oneofs.iter().zip(&file.locations.oneofs) {
            self.comment(file, "COMMENT_ONEOF", "Oneof", &oneof.name, route);
        }
        for (at, service) in unit.services.iter().enumerate() {
            let route = [SERVICE, index(at)];
            self.comment(file, "COMMENT_SERVICE", "Service", &service.name, &route);
            for (at, method) in service.methods.iter().enumerate() {
                if let Some(method) = unit.methods.get(*method) {
                    let route = extend(&route, &[2, index(at)]);
                    self.comment(file, "COMMENT_RPC", "RPC", &method.name, &route);
                }
            }
        }
    }
}
