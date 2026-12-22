/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeMap;

use super::super::locate::{Route, SERVICE, extend, index};
use super::super::names::{last_name, pascal_case, quote};
use super::super::unit::Unit;
use super::{Analysis, Checker};
use crate::proto::tree::TypeList;
use crate::proto::{Keyword, Tokens};

const EMPTY: &str = "google.protobuf.Empty";
const UNIQUE: &str = "RPC_REQUEST_RESPONSE_UNIQUE";

struct Call {
    file: usize,
    route: Route,
    name: String,
    request: Option<String>,
    response: Option<String>,
}

fn is_stream(tokens: &Tokens<'_>, list: Option<&TypeList>) -> bool {
    list.and_then(|list| list.types.first()).is_some_and(|ty| {
        ty.value
            .prefixes()
            .any(|prefix| tokens.is(prefix, Keyword::Stream))
    })
}

fn written_name(unit: &Unit<'_>, list: Option<&TypeList>) -> Option<String> {
    let ty = list?.types.first()?.value.without_prefixes();
    let crate::proto::tree::Type::Path(path) = ty else {
        return None;
    };
    Some(super::super::unit::canonical(unit.tokens(), *path))
}

impl<'p, 'a> Checker<'p, 'a> {
    pub(super) fn methods(&mut self, file: &Analysis<'p, 'a>) {
        let unit = file.unit;
        let tokens = unit.tokens();
        for (at, service) in unit.services.iter().enumerate() {
            for (position, method_at) in service.methods.iter().enumerate() {
                let Some(method) = unit.methods.get(*method_at) else {
                    continue;
                };
                let route = [SERVICE, index(at), 2, index(position)];
                let name = quote(&method.name);
                let signature = method.def.signature.as_ref();
                let inputs = signature.and_then(|signature| signature.inputs.as_ref());
                let outputs = signature.and_then(|signature| signature.outputs.as_ref());
                if self.on("RPC_NO_CLIENT_STREAMING") && is_stream(tokens, inputs) {
                    let text = format!("RPC {name} is client streaming.");
                    self.add(file, "RPC_NO_CLIENT_STREAMING", Some(&route), text);
                }
                if self.on("RPC_NO_SERVER_STREAMING") && is_stream(tokens, outputs) {
                    let text = format!("RPC {name} is server streaming.");
                    self.add(file, "RPC_NO_SERVER_STREAMING", Some(&route), text);
                }
                let written = |found, list| {
                    self.type_name(found)
                        .map(str::to_owned)
                        .or_else(|| written_name(unit, list))
                };
                let request = written(file.linked.requests.get(*method_at), inputs);
                let response = written(file.linked.responses.get(*method_at), outputs);
                let owner = &service.name;
                if let Some(ty) = request
                    && !(self.lint.allows.empty_requests && ty == EMPTY)
                {
                    let at = extend(&route, &[2]);
                    self.standard(file, "Request", &ty, [owner, &method.name], &at);
                }
                if let Some(ty) = response
                    && !(self.lint.allows.empty_responses && ty == EMPTY)
                {
                    let at = extend(&route, &[3]);
                    self.standard(file, "Response", &ty, [owner, &method.name], &at);
                }
            }
        }
    }

    fn standard(
        &mut self,
        file: &Analysis<'p, 'a>,
        suffix: &str,
        ty: &str,
        names: [&str; 2],
        route: &[i32],
    ) {
        let rule = if suffix == "Request" {
            "RPC_REQUEST_STANDARD_NAME"
        } else {
            "RPC_RESPONSE_STANDARD_NAME"
        };
        let [service, method] = names;
        let short = format!("{}{suffix}", pascal_case(method));
        let long = format!("{}{short}", pascal_case(service));
        let name = last_name(ty);
        if !self.on(rule) || name == short || name == long {
            return;
        }
        let noun = suffix.to_lowercase();
        let (name, short, long) = (quote(name), quote(&short), quote(&long));
        let text = format!("RPC {noun} type {name} should be named {short} or {long}.");
        self.add(file, rule, Some(route), text);
    }

    pub(super) fn unique_types(&mut self, files: &[Analysis<'p, 'a>]) {
        if !self.on(UNIQUE) {
            return;
        }
        let mut calls = Vec::new();
        for (file_at, file) in files.iter().enumerate() {
            for (at, service) in file.unit.services.iter().enumerate() {
                for (position, method_at) in service.methods.iter().enumerate() {
                    let Some(method) = file.unit.methods.get(*method_at) else {
                        continue;
                    };
                    let name = |found| self.type_name(found).map(str::to_owned);
                    calls.push(Call {
                        file: file_at,
                        route: vec![SERVICE, index(at), 2, index(position)],
                        name: method.name.clone(),
                        request: name(file.linked.requests.get(*method_at)),
                        response: name(file.linked.responses.get(*method_at)),
                    });
                }
            }
        }
        let report = |checker: &mut Self, call: &Call, text: String| {
            if let Some(file) = files.get(call.file) {
                checker.add(file, UNIQUE, Some(&call.route), text);
            }
        };
        let (requests, responses) = (
            self.lint.allows.empty_requests,
            self.lint.allows.empty_responses,
        );
        let mut uses: BTreeMap<&str, Vec<&Call>> = BTreeMap::new();
        for call in &calls {
            if let (Some(request), Some(response)) = (&call.request, &call.response)
                && request == response
            {
                let allowed = request == EMPTY && requests && responses;
                if !self.lint.allows.same_request_response && !allowed {
                    let (name, ty) = (quote(&call.name), quote(request));
                    let text =
                        format!("RPC {name} has the same type {ty} for the request and response.");
                    report(self, call, text);
                }
                uses.entry(request).or_default().push(call);
                continue;
            }
            for ty in [&call.request, &call.response].into_iter().flatten() {
                uses.entry(ty).or_default().push(call);
            }
        }
        for (ty, calls) in uses {
            if calls.len() == 1 {
                continue;
            }
            let quoted = quote(ty);
            if ty != EMPTY || !(requests || responses) {
                for call in calls {
                    let text = format!(
                        "{quoted} is used as the request or response type for multiple RPCs."
                    );
                    report(self, call, text);
                }
                continue;
            }
            for (allowed, noun) in [(requests, "request"), (responses, "response")] {
                let matching: Vec<&Call> = calls
                    .iter()
                    .copied()
                    .filter(|call| {
                        let side = if noun == "request" {
                            &call.request
                        } else {
                            &call.response
                        };
                        side.as_deref() == Some(EMPTY)
                    })
                    .collect();
                if !allowed && matching.len() > 1 {
                    for call in matching {
                        let text = format!("{quoted} is used as the {noun} for multiple RPCs.");
                        report(self, call, text);
                    }
                }
            }
        }
    }
}
