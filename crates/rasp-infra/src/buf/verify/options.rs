/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::super::link::{Found, Symbol, SymbolKind};
use super::super::option::{OptionUse, Place};
use super::super::unit::{Edition, canonical, integer_of};
use super::Verifier;
use crate::proto::tree::{Expr, FieldExpr, PathComponent};
use crate::proto::{Keyword, Span, TokenKind};

const MAX_DEPTH: usize = 64;

struct Step {
    member: Symbol,
    span: Span,
}

impl Verifier<'_, '_> {
    fn root(&self, place: Place) -> Option<Symbol> {
        let unit = self.unit;
        let name = match place {
            Place::File => "FileOptions",
            Place::Type(at) if unit.types.get(at)?.is_enum => "EnumOptions",
            Place::Type(_) => "MessageOptions",
            Place::Member(at) => {
                let owner = unit.members.get(at)?.parent;
                let owner = owner.and_then(|at| unit.types.get(at));
                if owner.is_some_and(|ty| ty.is_enum) {
                    "EnumValueOptions"
                } else {
                    "FieldOptions"
                }
            }
            Place::Oneof(_) => "OneofOptions",
            Place::Range(_) => "ExtensionRangeOptions",
            Place::Service(_) => "ServiceOptions",
            Place::Method(_) => "MethodOptions",
        };
        self.program
            .symbol(&format!("google.protobuf.{name}"))
            .find(|symbol| {
                symbol.kind == SymbolKind::Message
                    && self
                        .program
                        .units
                        .get(symbol.unit)
                        .is_some_and(|unit| unit.path == "google/protobuf/descriptor.proto")
            })
    }

    fn field(&self, message: Symbol, name: &str) -> Option<Symbol> {
        let unit = self.program.units.get(message.unit)?;
        let ty = self.type_at(message)?;
        let at = ty.members.iter().copied().find(|at| {
            unit.members
                .get(*at)
                .is_some_and(|member| member.name == name)
        })?;
        Some(Symbol {
            kind: SymbolKind::Field,
            unit: message.unit,
            at,
        })
    }

    fn is_repeated(&self, member: Symbol) -> bool {
        let Some(unit) = self.program.units.get(member.unit) else {
            return false;
        };
        let tokens = unit.tokens();
        let Some(found) = self.program.member(member) else {
            return false;
        };
        let ty = found.def.and_then(|def| def.ty.as_ref());
        found.entry.is_some()
            || ty.is_some_and(|ty| {
                ty.prefixes()
                    .any(|prefix| tokens.is(prefix, Keyword::Repeated))
            })
    }

    pub(super) fn options(&mut self) {
        let linked = self.linked;
        let mut set: HashMap<(Place, String), bool> = HashMap::new();
        for option in &linked.options {
            let Some(root) = self.root(option.place) else {
                continue;
            };
            let Some(step) = self.walk(option, root) else {
                continue;
            };
            let repeated = self.is_repeated(step.member);
            let mut prefix = String::new();
            let mut again = false;
            let path = canonical(self.tokens(), option.path);
            for (at, _) in path.match_indices('.').chain([(path.len(), "")]) {
                let part = path.get(..at).unwrap_or_default();
                if part.matches('(').count() != part.matches(')').count() {
                    continue;
                }
                part.clone_into(&mut prefix);
                let last = at == path.len();
                let old = set.get(&(option.place, prefix.clone())).copied();
                again |= if last { old.is_some() } else { old == Some(true) };
                if !last && old.is_none() {
                    set.insert((option.place, prefix.clone()), false);
                }
            }
            if again && !repeated {
                self.set_again(option, step.member);
                continue;
            }
            set.insert((option.place, path), !repeated);
            if let Some(value) = option.value {
                self.value(&option.scope, step.member, value, 0);
            }
        }
    }

    fn set_again(&mut self, option: &OptionUse<'_>, member: Symbol) {
        let tokens = self.tokens();
        let single = option.path.ident(tokens).is_some();
        let name = self.program.full_name(member);
        let text = if single {
            let name = super::last_name(name);
            format!("option `{name}` set multiple times")
        } else {
            format!("{} `{name}` set multiple times", member.kind.noun())
        };
        self.issue(option.path.span(tokens), text);
    }

    fn walk(&mut self, option: &OptionUse<'_>, root: Symbol) -> Option<Step> {
        let tokens = self.tokens();
        let mut extensions = option.extensions.iter();
        let mut message = root;
        let components: Vec<PathComponent> = option.path.components(tokens).collect();
        let last = components.len().checked_sub(1)?;
        for (index, component) in components.iter().enumerate() {
            let span = component.name.map(|name| tokens.span(name))?;
            let member = if component.extension(tokens).is_some() {
                let Some(Found::Symbol(member)) = extensions.next() else {
                    return None;
                };
                let container = self.container(*member)?;
                if container != message {
                    let wanted = self.program.full_name(message);
                    let found = self.program.full_name(container);
                    let noun = member.kind.noun();
                    self.issue(
                        span,
                        format!("expected `{wanted}` extension, found {noun} in `{found}`"),
                    );
                    return None;
                }
                *member
            } else {
                let name = tokens.text(component.ident(tokens)?);
                let pseudo = matches!(name, "default" | "json_name")
                    && index == 0
                    && matches!(option.place, Place::Member(_));
                if pseudo {
                    self.pseudo(option, name);
                    return None;
                }
                let Some(member) = self.field(message, name) else {
                    let owner = self.program.full_name(message);
                    self.issue(
                        span,
                        format!("cannot find message field `{name}` in `{owner}`"),
                    );
                    return None;
                };
                if index == 0 && name == "features" && self.unit.edition < Edition::Edition2023 {
                    let syntax = if self.unit.edition == Edition::Proto2 {
                        "proto2"
                    } else {
                        "proto3"
                    };
                    self.issue(span, format!("`features` cannot be set in {syntax}"));
                }
                member
            };
            if index == last {
                return Some(Step { member, span });
            }
            let element = self.element(member)?;
            let repeated = self.is_repeated(member);
            match element {
                Found::Symbol(symbol) if symbol.kind == SymbolKind::Message && !repeated => {
                    message = symbol;
                }
                found => {
                    let name = self.describe(found)?;
                    let name = if repeated {
                        let quoted = name.find('`').and_then(|at| name.get(at..));
                        format!("repeated {}", quoted.unwrap_or_default())
                    } else {
                        name
                    };
                    let next = components.get(index + 1).and_then(|next| next.name);
                    let span = next.map_or(span, |next| tokens.span(next));
                    self.issue(span, format!("expected singular message, found {name}"));
                    return None;
                }
            }
        }
        None
    }

    fn pseudo(&mut self, option: &OptionUse<'_>, name: &str) {
        if name != "default" {
            return;
        }
        let Place::Member(at) = option.place else {
            return;
        };
        if self.unit.edition == Edition::Proto3 {
            self.issue(self.option_span(option), "custom default in \"proto3\"");
        }
        let member = Symbol {
            kind: SymbolKind::Field,
            unit: self.at,
            at,
        };
        if let Some(value) = option.value {
            self.value(&option.scope, member, value, 0);
        }
    }

    fn value(&mut self, scope: &str, member: Symbol, value: &Expr, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        if let Expr::Array(array) = value {
            if self.is_repeated(member) {
                for element in &array.elements {
                    self.value(scope, member, &element.value, depth + 1);
                }
            } else {
                self.mismatch(value);
            }
            return;
        }
        match self.element(member) {
            Some(Found::Scalar(keyword)) => self.scalar(keyword, value),
            Some(Found::Symbol(symbol)) if symbol.kind == SymbolKind::Enum => {
                self.enum_value(scope, symbol, value);
            }
            Some(Found::Symbol(message)) => {
                if let Expr::Dict(dict) = value {
                    for field in &dict.fields {
                        self.field_value(scope, message, &field.value, depth);
                    }
                } else {
                    self.mismatch(value);
                }
            }
            Some(Found::Missing | Found::Unknown) | None => {}
        }
    }

    fn mismatch(&mut self, value: &Expr) {
        self.issue(value.span(self.tokens()), "mismatched types");
    }

    fn enum_value(&mut self, scope: &str, ty: Symbol, value: &Expr) {
        let tokens = self.tokens();
        match value {
            Expr::Path(path) => {
                let name = tokens.slice(path.span(tokens));
                if self.field(ty, name).is_some() {
                    return;
                }
                if !self.linked.unknown && !self.can_see(scope, &canonical(tokens, *path)) {
                    let text = format!("cannot find `{name}` in this scope");
                    self.issue(path.span(tokens), text);
                }
            }
            Expr::Dict(_) => self.mismatch(value),
            Expr::Literal(token) if tokens.kind(*token) == TokenKind::String => {
                self.mismatch(value);
            }
            _ => {}
        }
    }

    fn can_see(&self, scope: &str, name: &str) -> bool {
        let mut scope = scope;
        loop {
            let full = super::super::names::append(scope, name.trim_start_matches('.'));
            let seen = self
                .program
                .symbol(&full)
                .any(|symbol| symbol.unit == self.at || self.linked.sees(symbol.unit));
            if seen || Keyword::from_word(name).is_some() {
                return true;
            }
            if scope.is_empty() {
                return false;
            }
            scope = super::super::names::scope_of(scope);
        }
    }

    fn scalar(&mut self, keyword: Keyword, value: &Expr) {
        let tokens = self.tokens();
        let (literal, negative) = match value {
            Expr::Prefixed(prefixed) => (prefixed.expr.as_ref(), true),
            value => (Some(value), false),
        };
        let is_text = matches!(keyword, Keyword::String | Keyword::Bytes);
        match literal {
            Some(Expr::Literal(token)) if tokens.kind(*token) == TokenKind::String => {
                if !is_text {
                    self.mismatch(value);
                }
            }
            Some(Expr::Literal(token)) => {
                if is_text || keyword == Keyword::Bool {
                    self.mismatch(value);
                    return;
                }
                if matches!(keyword, Keyword::Float | Keyword::Double) {
                    return;
                }
                if crate::proto::Number::parse(tokens.text(*token)).is_float {
                    self.mismatch(value);
                    return;
                }
                let number = integer_of(tokens, value);
                if !number.is_some_and(|number| fits(keyword, number)) {
                    let name = keyword.as_str();
                    let text = format!("literal out of range for `{name}`");
                    let _ = negative;
                    self.issue(value.span(tokens), text);
                }
            }
            Some(Expr::Path(path)) if keyword != Keyword::Bool => {
                if matches!(path.keyword(tokens), Some(Keyword::True | Keyword::False)) {
                    self.mismatch(value);
                }
            }
            Some(Expr::Dict(_)) => self.mismatch(value),
            _ => {}
        }
    }

    fn field_value(&mut self, scope: &str, message: Symbol, field: &FieldExpr, depth: usize) {
        let tokens = self.tokens();
        let (Some(key), Some(value)) = (&field.key, &field.value) else {
            return;
        };
        let Expr::Path(path) = key else { return };
        let Some(name) = path.ident(tokens) else {
            return;
        };
        let name = tokens.text(name);
        if let Some(member) = self.field(message, name) {
            self.value(scope, member, value, depth + 1);
        } else if !self.can_see(scope, name)
            && let Some(span) = field.span(tokens)
        {
            let owner = self.program.full_name(message);
            self.issue(
                span,
                format!("cannot resolve message field name for `{owner}`"),
            );
        }
    }
}

fn fits(keyword: Keyword, number: i128) -> bool {
    let (low, high): (i128, i128) = match keyword {
        Keyword::Int32 | Keyword::Sint32 | Keyword::Sfixed32 => (i32::MIN.into(), i32::MAX.into()),
        Keyword::Uint32 | Keyword::Fixed32 => (0, u32::MAX.into()),
        Keyword::Int64 | Keyword::Sint64 | Keyword::Sfixed64 => (i64::MIN.into(), i64::MAX.into()),
        _ => (0, u64::MAX.into()),
    };
    (low..=high).contains(&number)
}
