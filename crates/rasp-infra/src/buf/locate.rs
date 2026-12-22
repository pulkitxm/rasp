/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::comments::Leading;
use super::lines::Range;
use super::unit::{Member, MemberKind, Type, Unit};
use crate::limit;
use crate::proto::tree::{CompactOptions, Decl, Def, DefKind, Expr, Path, TypeList};
use crate::proto::{Keyword, Span, TokenId, Tokens};

pub(super) type Route = Vec<i32>;

#[derive(Debug, Clone, Copy)]
pub(super) struct Location {
    pub(super) range: Range,
    comments: Option<TokenId>,
}

pub(super) struct Locations {
    found: HashMap<Route, Location>,
    leading: Leading,
    pub(super) types: Vec<Route>,
    pub(super) members: Vec<Route>,
    pub(super) member_at: HashMap<Route, usize>,
    pub(super) oneofs: Vec<Route>,
}

struct Locator<'u, 'a> {
    unit: &'u Unit<'a>,
    tokens: &'a Tokens<'a>,
    route: Route,
    out: Locations,
}

pub(super) const PACKAGE: &[i32] = &[2];
pub(super) const IMPORT: i32 = 3;
const MESSAGE: i32 = 4;
const ENUM: i32 = 5;
pub(super) const SERVICE: i32 = 6;
const EXTENSION: i32 = 7;
pub(super) const FILE_OPTIONS: i32 = 8;
const OPTION_IMPORT: i32 = 15;

pub(super) fn index(at: usize) -> i32 {
    i32::try_from(at).unwrap_or(i32::MAX)
}

pub(super) fn extend(route: &[i32], more: &[i32]) -> Route {
    let mut output = Vec::with_capacity(route.len() + more.len());
    output.extend_from_slice(route);
    output.extend_from_slice(more);
    output
}

impl Locations {
    pub(super) fn new(unit: &Unit<'_>) -> Self {
        let tokens = unit.tokens();
        let mut locator = Locator {
            unit,
            tokens,
            route: Vec::new(),
            out: Self {
                found: HashMap::new(),
                leading: Leading::new(tokens),
                types: vec![Vec::new(); unit.types.len()],
                member_at: HashMap::new(),
                members: vec![Vec::new(); unit.members.len()],
                oneofs: vec![Vec::new(); unit.oneofs.len()],
            },
        };
        locator.file();
        locator.out
    }

    pub(super) fn get(&self, route: &[i32]) -> Option<Location> {
        self.found.get(route).copied()
    }

    pub(super) fn comment_before(&self, tokens: &Tokens<'_>, offset: usize) -> String {
        tokens
            .starting_at(offset)
            .map_or_default(|token| self.leading.text(tokens, token))
    }

    pub(super) fn comment(&self, tokens: &Tokens<'_>, route: &[i32]) -> String {
        self.get(route)
            .and_then(|location| location.comments)
            .map_or_default(|token| self.leading.text(tokens, token))
    }
}

impl<'a> Locator<'_, 'a> {
    fn within(&mut self, more: &[i32], run: impl FnOnce(&mut Self)) {
        let length = self.route.len();
        self.route.extend_from_slice(more);
        run(self);
        self.route.truncate(length);
    }

    fn put(&mut self, more: &[i32], at: Span, commented: Option<usize>) {
        if limit::step() {
            return;
        }
        let location = Location {
            range: self.unit.lines.range(at),
            comments: commented.and_then(|offset| self.tokens.starting_at(offset)),
        };
        self.out
            .found
            .entry(extend(&self.route, more))
            .and_modify(|found| {
                if location.range.sorts_before(&found.range) {
                    *found = location;
                }
            })
            .or_insert(location);
    }

    fn span(&mut self, more: &[i32], span: Span) {
        self.put(more, span, None);
    }

    fn commented(&mut self, more: &[i32], span: Span) {
        self.put(more, span, Some(span.start));
    }

    fn ident(&mut self, more: &[i32], name: Option<Path>) {
        if let Some(ident) = name.and_then(|name| name.ident(self.tokens)) {
            self.span(more, self.tokens.span(ident));
        }
    }

    fn expr(&mut self, more: &[i32], expr: Option<&Expr>) {
        if let Some(expr) = expr {
            self.span(more, expr.span(self.tokens));
        }
    }

    fn options(&mut self, options: Option<&CompactOptions>, tag: i32) {
        if let Some(options) = options {
            self.span(&[tag], options.span(self.tokens));
            let list: Vec<_> = options.entries.iter().map(|entry| &entry.value).collect();
            for option in list {
                self.option(&[tag], option.path, option.span(self.tokens), false);
            }
        }
    }

    fn option(&mut self, tag: &[i32], path: Path, span: Span, commented: bool) {
        let known = path
            .keyword(self.tokens)
            .is_none()
            .then(|| path.ident(self.tokens))
            .flatten()
            .and_then(|ident| option_number(tag, self.route.is_empty(), self.tokens.text(ident)));
        if let Some(number) = known {
            let route = extend(tag, &[number]);
            self.put(&route, span, commented.then_some(span.start));
        }
    }

    fn body_options(&mut self, def: &'a Def, tag: i32) {
        for decl in def.body.iter().flat_map(|body| &body.decls) {
            if let Decl::Def(option) = decl
                && option.kind == DefKind::Option
            {
                self.option_decl(option, tag);
            }
        }
    }

    fn option_decl(&mut self, option: &Def, tag: i32) {
        let span = option.span(self.tokens);
        self.span(&[tag], span);
        if let Some(path) = option.name {
            self.option(&[tag], path, span, true);
        }
    }

    fn file(&mut self) {
        let unit = self.unit;
        if let Some(package) = unit.package_decl {
            self.commented(PACKAGE, package.span(self.tokens));
        }
        if let Some(syntax) = unit.syntax {
            self.commented(&[12], syntax.span(self.tokens));
        }
        let mut options = 0;
        for (at, import) in unit.imports.iter().enumerate() {
            let span = import.decl.span(self.tokens);
            if import.option {
                self.commented(&[OPTION_IMPORT, options], span);
                options += 1;
            } else {
                self.commented(&[IMPORT, index(at)], span);
            }
        }
        self.nested(&unit.top, [ENUM, MESSAGE]);
        for (at, service) in unit.services.iter().enumerate() {
            self.within(&[SERVICE, index(at)], |this| {
                this.commented(&[], service.def.span(this.tokens));
                this.ident(&[1], service.def.name);
                for (at, method) in service.methods.iter().enumerate() {
                    let Some(method) = unit.methods.get(*method) else {
                        continue;
                    };
                    this.within(&[2, index(at)], |this| this.method(method.def));
                }
                this.body_options(service.def, 3);
            });
        }
        let top: Vec<usize> = (0..unit.extends.len())
            .filter(|extend| {
                unit.extends
                    .get(*extend)
                    .is_some_and(|extend| extend.parent.is_none())
            })
            .collect();
        self.extends(&top, EXTENSION);
        for option in &unit.options {
            self.option_decl(option, FILE_OPTIONS);
        }
    }

    fn nested(&mut self, types: &[usize], tags: [i32; 2]) {
        let [enum_tag, message_tag] = tags;
        let (mut enums, mut messages) = (0, 0);
        for at in types {
            let Some(ty) = self.unit.types.get(*at) else {
                continue;
            };
            let (tag, count) = if ty.is_enum {
                (enum_tag, &mut enums)
            } else {
                (message_tag, &mut messages)
            };
            let step = [tag, *count];
            *count += 1;
            self.within(&step, |this| {
                if let Some(route) = this.out.types.get_mut(*at) {
                    route.clone_from(&this.route);
                }
                if ty.map_field.is_some() {
                    return;
                }
                this.header(ty);
                if ty.is_enum {
                    this.enumeration(ty);
                } else {
                    this.message(ty);
                }
            });
        }
    }

    fn header(&mut self, ty: &Type<'a>) {
        let whole = ty.def.span(self.tokens);
        let mut span = whole;
        if ty.visibility.is_some()
            && let Some(keyword) = ty.def.keyword(self.tokens)
        {
            span.start = self.tokens.span(keyword).start;
        }
        self.put(&[], span, Some(whole.start));
        self.ident(&[1], ty.def.name);
    }

    fn ranges(&mut self, ty: &Type<'a>, tags: [i32; 3]) {
        let [names, numbers, extensions] = tags;
        let decls = ty.def.body.iter().flat_map(|body| &body.decls);
        let mut seen = [false; 2];
        let [seen_names, seen_numbers] = &mut seen;
        for decl in decls {
            let Decl::Range(range) = decl else { continue };
            let span = range.span(self.tokens);
            if !range.is_reserved(self.tokens) {
                self.commented(&[extensions], span);
                continue;
            }
            for item in &range.ranges {
                let by_name = match &item.value {
                    Expr::Path(path) => path.ident(self.tokens).is_some(),
                    Expr::Literal(token) => {
                        self.tokens.kind(*token) == crate::proto::TokenKind::String
                    }
                    _ => false,
                };
                let (tag, seen) = if by_name {
                    (names, &mut *seen_names)
                } else {
                    (numbers, &mut *seen_numbers)
                };
                if !*seen {
                    *seen = true;
                    self.commented(&[tag], span);
                }
            }
        }
    }

    fn message(&mut self, ty: &Type<'a>) {
        for (at, field) in ty.members.iter().enumerate() {
            self.within(&[2, index(at)], |this| this.member(*field));
        }
        self.extends(&ty.extends, 6);
        self.nested(&ty.nested, [4, 3]);
        self.ranges(ty, [10, 9, 5]);
        for (at, oneof) in ty.oneofs.iter().enumerate() {
            let Some(def) = self.unit.oneofs.get(*oneof).map(|oneof| oneof.def) else {
                continue;
            };
            self.within(&[8, index(at)], |this| {
                if let Some(route) = this.out.oneofs.get_mut(*oneof) {
                    route.clone_from(&this.route);
                }
                this.commented(&[], def.span(this.tokens));
                this.ident(&[1], def.name);
                this.body_options(def, 2);
            });
        }
        self.body_options(ty.def, 7);
    }

    fn enumeration(&mut self, ty: &Type<'a>) {
        for (at, value) in ty.members.iter().enumerate() {
            self.within(&[2, index(at)], |this| this.member(*value));
        }
        self.ranges(ty, [5, 4, 4]);
        self.body_options(ty.def, 3);
    }

    fn extends(&mut self, extends: &[usize], tag: i32) {
        let mut count = 0;
        for at in extends {
            let Some(extend) = self.unit.extends.get(*at) else {
                continue;
            };
            self.commented(&[tag], extend.def.span(self.tokens));
            for member in &extend.members {
                self.within(&[tag, count], |this| {
                    this.member(*member);
                    if let Some(name) = extend.def.name {
                        this.span(&[2], name.span(this.tokens));
                    }
                });
                count += 1;
            }
        }
    }

    fn member(&mut self, at: usize) {
        let Some(member) = self.unit.members.get(at) else {
            return;
        };
        self.out.member_at.entry(self.route.clone()).or_insert(at);
        if let Some(route) = self.out.members.get_mut(at) {
            route.clone_from(&self.route);
        }
        let Some(def) = member.def else { return };
        let span = def.span(self.tokens);
        self.put(&[], span, (!member.group).then_some(span.start));
        self.ident(&[1], def.name);
        if member.kind == MemberKind::EnumValue {
            self.expr(&[2], def.value.as_ref());
            self.options(def.options.as_ref(), 3);
        } else {
            self.field(member, def);
        }
    }

    fn field(&mut self, member: &Member<'a>, def: &'a Def) {
        self.expr(&[3], def.value.as_ref());
        if let Some(ty) = &def.ty {
            if let Some(label) = ty.prefixes().last() {
                self.span(&[4], self.tokens.span(label));
            }
            let span = ty.without_prefixes().span(self.tokens);
            let scalar = !member.group && scalar_of(self.tokens, def).is_some();
            self.span(&[if scalar { 5 } else { 6 }], span);
        }
        self.options(def.options.as_ref(), 8);
    }

    fn method(&mut self, def: &'a Def) {
        self.commented(&[], def.span(self.tokens));
        self.ident(&[1], def.name);
        let signature = def.signature.as_ref();
        self.method_type(signature.and_then(|signature| signature.inputs.as_ref()), 2);
        self.method_type(
            signature.and_then(|signature| signature.outputs.as_ref()),
            3,
        );
        self.body_options(def, 4);
    }

    fn method_type(&mut self, list: Option<&TypeList>, tag: i32) {
        if let Some(ty) = list.and_then(|list| list.types.first()) {
            let span = ty.value.without_prefixes().span(self.tokens);
            self.span(&[tag], span);
        }
    }
}

pub(super) fn scalar_of(tokens: &Tokens<'_>, def: &Def) -> Option<Keyword> {
    let crate::proto::tree::Type::Path(path) = def.ty.as_ref()?.without_prefixes() else {
        return None;
    };
    path.keyword(tokens).filter(|keyword| is_scalar(*keyword))
}

pub(super) fn is_scalar(keyword: Keyword) -> bool {
    matches!(
        keyword,
        Keyword::Int32
            | Keyword::Int64
            | Keyword::Uint32
            | Keyword::Uint64
            | Keyword::Sint32
            | Keyword::Sint64
            | Keyword::Fixed32
            | Keyword::Fixed64
            | Keyword::Sfixed32
            | Keyword::Sfixed64
            | Keyword::Float
            | Keyword::Double
            | Keyword::Bool
            | Keyword::String
            | Keyword::Bytes
    )
}

fn option_number(tag: &[i32], top: bool, name: &str) -> Option<i32> {
    let file = top && tag == [FILE_OPTIONS];
    Some(match name {
        "java_package" if file => 1,
        "java_multiple_files" if file => 10,
        "go_package" if file => 11,
        "csharp_namespace" if file => 37,
        "swift_prefix" if file => 39,
        "php_namespace" if file => 41,
        "ruby_package" if file => 45,
        "allow_alias" if !file => 2,
        _ => return None,
    })
}
