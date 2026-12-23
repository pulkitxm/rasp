/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeMap;

use super::super::link::Found;
use super::super::names::quote;
use super::super::option::Place as Owner;
use super::image::{At, Side};
use super::{Comparison, place};
use crate::limit;
use crate::proto::Keyword;

const REQUEST: i32 = 2;
const RESPONSE: i32 = 3;
const IDEMPOTENCY: i32 = 34;
const LEVELS: [&str; 3] = ["IDEMPOTENCY_UNKNOWN", "NO_SIDE_EFFECTS", "IDEMPOTENT"];

#[derive(Clone, Copy)]
struct Method {
    service: At,
    position: usize,
    at: usize,
}

fn methods<'i>(side: &Side<'i>, service: At) -> BTreeMap<&'i str, Method> {
    let unit = side.unit(service.unit);
    let found = unit.and_then(|unit| unit.services.get(service.at));
    let positions = found
        .into_iter()
        .flat_map(|found| found.methods.iter().enumerate());
    positions
        .filter_map(|(position, at)| {
            let method = Method {
                service,
                position,
                at: *at,
            };
            Some((unit?.methods.get(*at)?.name.as_str(), method))
        })
        .collect()
}

fn streams(side: &Side<'_>, method: Method) -> [bool; 2] {
    let unit = side.unit(method.service.unit);
    let found = unit.and_then(|unit| Some((unit.tokens(), unit.methods.get(method.at)?)));
    let Some((tokens, signature)) =
        found.and_then(|(tokens, method)| Some((tokens, method.def.signature.as_ref()?)))
    else {
        return [false; 2];
    };
    [&signature.inputs, &signature.outputs].map(|list| {
        let ty = list.as_ref().and_then(|list| list.types.first());
        ty.is_some_and(|ty| {
            let mut prefixes = ty.value.prefixes();
            prefixes.any(|prefix| tokens.is(prefix, Keyword::Stream))
        })
    })
}

fn types(side: &Side<'_>, method: Method) -> [Found; 2] {
    let Some(linked) = side.linked(method.service.unit) else {
        return [Found::Unknown; 2];
    };
    [&linked.requests, &linked.responses]
        .map(|list| list.get(method.at).copied().unwrap_or(Found::Unknown))
}

fn level(side: &Side<'_>, method: Method) -> &'static str {
    let route = [IDEMPOTENCY];
    side.enum_option(method.service.unit, Owner::Method(method.at), &route)
        .and_then(|number| usize::try_from(number).ok())
        .and_then(|at| LEVELS.get(at))
        .unwrap_or(&"IDEMPOTENCY_UNKNOWN")
}

impl Comparison<'_, '_> {
    pub(super) fn service(&mut self, service: At, old: At) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let owner = new_side
            .unit(service.unit)
            .and_then(|unit| unit.services.get(service.at));
        let owner = quote(owner.map_or("", |owner| &owner.name));
        let held = methods(new_side, service);
        for (name, old_method) in methods(old_side, old) {
            if limit::step() {
                return;
            }
            let text = format!("RPC {} on service {owner}", quote(name));
            if let Some(method) = held.get(name) {
                self.method(*method, old_method, &text);
            } else if self.on("RPC_NO_DELETE") {
                let message = format!("Previously present {text} was deleted.");
                let place = place(service, new_side.service_range(service));
                self.add("RPC_NO_DELETE", Some(place), Some(old.unit), message);
            }
        }
    }

    fn method_changed(
        &mut self,
        rule: &'static str,
        [new, old]: [Method; 2],
        part: &[i32],
        message: String,
    ) {
        let range = self.new.side.method_range(new.service, new.position, part);
        let place = place(new.service, range);
        self.add(rule, Some(place), Some(old.service.unit), message);
    }

    fn method(&mut self, new: Method, old: Method, text: &str) {
        let (new_side, old_side) = (self.new.side, self.old.side);
        let sides = [
            ("RPC_SAME_CLIENT_STREAMING", "client"),
            ("RPC_SAME_SERVER_STREAMING", "server"),
        ];
        let found = streams(new_side, new)
            .into_iter()
            .zip(streams(old_side, old));
        for ((rule, side), (is_stream, was_stream)) in sides.into_iter().zip(found) {
            if self.on(rule) && is_stream != was_stream {
                let name = |stream| if stream { "streaming" } else { "unary" };
                let message = format!(
                    "{text} changed from {side} {} to {side} {}.",
                    name(was_stream),
                    name(is_stream)
                );
                self.method_changed(rule, [new, old], &[], message);
            }
        }
        let sides = [
            ("RPC_SAME_REQUEST_TYPE", "request", REQUEST),
            ("RPC_SAME_RESPONSE_TYPE", "response", RESPONSE),
        ];
        let found = types(new_side, new).into_iter().zip(types(old_side, old));
        for ((rule, noun, part), (ty, old_ty)) in sides.into_iter().zip(found) {
            if self.on(rule)
                && let Some((ty, old_ty)) = new_side.name_of(ty).zip(old_side.name_of(old_ty))
                && ty != old_ty
            {
                let message = format!(
                    "{text} changed {noun} type from {} to {}.",
                    quote(old_ty),
                    quote(ty)
                );
                self.method_changed(rule, [new, old], &[part], message);
            }
        }
        let (level, old_level) = (level(new_side, new), level(old_side, old));
        let rule = "RPC_SAME_IDEMPOTENCY_LEVEL";
        if self.on(rule) && level != old_level {
            let message = format!(
                "{text} changed option \"idempotency_level\" from \"{old_level}\" to \"{level}\"."
            );
            let range = |side: &Side<'_>, method: Method| {
                let owner = Owner::Method(method.at);
                side.exact_option_range(method.service.unit, owner, &[IDEMPOTENCY])
            };
            let old_unit = range(old_side, old).map(|_| old.service.unit);
            let place = place(new.service, range(new_side, new));
            self.add(rule, Some(place), old_unit, message);
        }
    }
}
