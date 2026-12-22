/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::link::{Found, Issue};
use super::names::scope_of;
use super::unit::Unit;
use crate::proto::tree::{Decl, Def, DefKind, Expr, Path};
use crate::proto::{Keyword, Span, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Place {
    File,
    Type(usize),
    Member(usize),
    Oneof(usize),
    Range(usize, usize),
    Service(usize),
    Method(usize),
}

#[derive(Debug)]
pub(super) struct OptionUse<'a> {
    pub(super) place: Place,
    pub(super) scope: String,
    pub(super) path: Path,
    pub(super) value: Option<&'a Expr>,
    pub(super) decl: Option<Span>,
    pub(super) extensions: Vec<Found>,
    pub(super) keys: HashMap<usize, Found>,
    pub(super) issues: Vec<Issue>,
}

struct Collector<'u, 'a> {
    unit: &'u Unit<'a>,
    found: Vec<OptionUse<'a>>,
    stop: Option<usize>,
}

impl<'a> Collector<'_, 'a> {
    fn add(&mut self, place: Place, scope: &str, path: Path, value: Option<&'a Expr>) {
        self.found.push(OptionUse {
            place,
            scope: scope.to_owned(),
            path,
            value,
            decl: None,
            extensions: Vec::new(),
            keys: HashMap::new(),
            issues: Vec::new(),
        });
    }

    fn body(&mut self, place: Place, scope: &str, def: &'a Def) {
        for decl in def.body.iter().flat_map(|body| &body.decls) {
            self.decl(place, scope, decl);
        }
    }

    fn decl(&mut self, place: Place, scope: &str, decl: &'a Decl) {
        if let Decl::Def(option) = decl
            && option.kind == DefKind::Option
        {
            match option.name {
                Some(path) => {
                    self.add(place, scope, path, option.value.as_ref());
                    if let Some(found) = self.found.last_mut() {
                        found.decl = Some(option.span(self.unit.tokens()));
                    }
                }
                None => self.stop = self.stop.or(Some(self.found.len())),
            }
        }
    }

    fn member(&mut self, at: usize) {
        let Some(member) = self.unit.members.get(at) else {
            return;
        };
        let options = member.def.and_then(|def| def.options.as_ref());
        for entry in options.iter().flat_map(|options| &options.entries) {
            let option = &entry.value;
            let scope = scope_of(&member.full_name);
            self.add(Place::Member(at), scope, option.path, Some(&option.value));
        }
    }

    fn unit(&mut self) {
        let unit = self.unit;
        for decl in &unit.file.decls {
            self.decl(Place::File, &unit.package, decl);
        }
        for (at, ty) in unit.types.iter().enumerate() {
            if ty.map_field.is_some() {
                continue;
            }
            let scope = scope_of(&ty.full_name);
            self.body(Place::Type(at), scope, ty.def);
            for member in &ty.members {
                self.member(*member);
            }
            for oneof in &ty.oneofs {
                if let Some(oneof_ref) = unit.oneofs.get(*oneof) {
                    self.body(Place::Oneof(*oneof), &ty.full_name, oneof_ref.def);
                }
            }
            let decls = ty.def.body.iter().flat_map(|body| &body.decls);
            for (index, decl) in decls.enumerate() {
                let Decl::Range(range) = decl else { continue };
                for entry in range.options.iter().flat_map(|options| &options.entries) {
                    let option = &entry.value;
                    self.add(
                        Place::Range(at, index),
                        scope,
                        option.path,
                        Some(&option.value),
                    );
                }
            }
        }
        for member in unit.extends.iter().flat_map(|extend| &extend.members) {
            self.member(*member);
        }
        for (at, service) in unit.services.iter().enumerate() {
            self.body(Place::Service(at), &unit.package, service.def);
        }
        for (at, method) in unit.methods.iter().enumerate() {
            self.body(Place::Method(at), scope_of(&method.full_name), method.def);
        }
    }
}

pub(super) fn collect<'a>(unit: &Unit<'a>) -> (Vec<OptionUse<'a>>, Option<usize>) {
    let mut collector = Collector {
        unit,
        found: Vec::new(),
        stop: None,
    };
    collector.unit();
    (collector.found, collector.stop)
}

pub(super) fn allows_alias(tokens: &Tokens<'_>, options: &[OptionUse<'_>], at: usize) -> bool {
    options.iter().any(|option| {
        option.place == Place::Type(at)
            && option
                .path
                .ident(tokens)
                .is_some_and(|name| tokens.text(name) == "allow_alias")
            && is_true(tokens, option.value)
    })
}

pub(super) fn is_true(tokens: &Tokens<'_>, value: Option<&Expr>) -> bool {
    matches!(value, Some(Expr::Path(path)) if path.keyword(tokens) == Some(Keyword::True))
}
