/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::{Evaluator, Goal, Item, Mark, Message, Slot, container};
use crate::buf::link::{Found, Symbol, SymbolKind, after_slash};
use crate::buf::unit::{canonical, integer_of};
use crate::limit;
use crate::proto::tree::{Expr, FieldExpr, Path};
use crate::proto::{Keyword, Number, Span, TokenKind, string_value};

const MAX_DEPTH: usize = 64;

struct Key {
    name: String,
    brackets: bool,
    is_path: bool,
    span: Span,
}

fn bounds(keyword: Keyword) -> (i128, i128) {
    match keyword {
        Keyword::Uint32 | Keyword::Fixed32 => (0, u32::MAX.into()),
        Keyword::Int64 | Keyword::Sint64 | Keyword::Sfixed64 => (i64::MIN.into(), i64::MAX.into()),
        Keyword::Uint64 | Keyword::Fixed64 => (0, u64::MAX.into()),
        _ => (i32::MIN.into(), i32::MAX.into()),
    }
}

fn is_float(keyword: Option<Keyword>) -> bool {
    matches!(keyword, Some(Keyword::Float | Keyword::Double))
}

fn float_of(text: &str) -> f64 {
    text.replace('_', "").parse().unwrap_or_default()
}

fn goal_type(found: Found) -> Option<(usize, usize)> {
    match found {
        Found::Symbol(symbol) => Some((symbol.unit, symbol.at)),
        _ => None,
    }
}

impl Evaluator<'_, '_> {
    pub(super) fn value(
        &mut self,
        goal: Goal<'_>,
        value: &Expr,
        items: &mut Vec<(Item, Span)>,
        depth: usize,
    ) -> bool {
        if depth > MAX_DEPTH || goal.ty == Found::Unknown || limit::step() {
            return false;
        }
        match value {
            Expr::Array(array) => {
                if !self.program.is_repeated(goal.member) {
                    self.mismatch(value);
                }
                let mut any = false;
                for element in &array.elements {
                    any |= self.value(goal, &element.value, items, depth + 1);
                }
                any
            }
            Expr::Dict(dict) => {
                let Found::Symbol(ty) = goal.ty else {
                    return self.mismatch(value);
                };
                if ty.kind != SymbolKind::Message {
                    return self.mismatch(value);
                }
                let mut message = Message::new(ty);
                let fields = dict.fields.iter().map(|field| &field.value);
                if self.program.full_name(ty) == "google.protobuf.Any"
                    && let Some(inner) = self.any(goal, dict.fields.iter().map(|f| &f.value), depth)
                {
                    message.slots.extend(inner);
                } else {
                    for field in fields {
                        self.entry(goal, &mut message, field, depth);
                    }
                }
                items.push((Item::Message(message), value.span(self.tokens())));
                true
            }
            _ => match self.bits(goal, value) {
                Some(item) => {
                    items.push((item, value.span(self.tokens())));
                    true
                }
                None => false,
            },
        }
    }

    fn any<'e>(
        &mut self,
        goal: Goal<'_>,
        fields: impl Iterator<Item = &'e FieldExpr>,
        depth: usize,
    ) -> Option<Vec<Slot>> {
        let mut found = None;
        let mut others = Vec::new();
        for field in fields {
            match self.key(field).filter(|key| key.name.contains('/')) {
                Some(key) if found.is_none() => found = Some((field, key)),
                _ => others.extend(field.key.as_ref().map(|key| key.span(self.tokens()))),
            }
        }
        let (field, key) = found?;
        for span in others {
            self.issue(span, "unexpected field in `Any` expression");
        }
        let (host, name) = key.name.rsplit_once('/').unwrap_or_default();
        let written = self.tokens().slice(key.span);
        let slash = written.rfind('/').unwrap_or_default();
        let domain = Span {
            end: key.span.start + slash,
            ..key.span
        };
        match host {
            "type.googleapis.com" | "type.googleprod.com" => {}
            "" => {
                let span = field.key.as_ref()?.span(self.tokens());
                self.issue(span, "missing domain in `Any` type URL");
            }
            host => {
                let text = format!("unsupported domain `{host}` in `Any` type URL");
                self.issue(domain, text);
            }
        }
        let typed = after_slash(self.tokens(), key.span);
        self.adopt(goal.option, typed);
        let Some(Found::Symbol(ty)) = goal.option.keys.get(&key.span.start) else {
            return Some(Vec::new());
        };
        if self.program.full_name(*ty) != name {
            self.issue(typed, "partly-qualified name in `Any` type URL");
        }
        let goal = Goal {
            ty: Found::Symbol(*ty),
            ..goal
        };
        let mut items = Vec::new();
        self.value(goal, field.value.as_ref()?, &mut items, depth + 1);
        Some(Vec::new())
    }

    fn key(&self, field: &FieldExpr) -> Option<Key> {
        let tokens = self.tokens();
        let (key, brackets) = match field.key.as_ref()? {
            Expr::Array(array) if array.elements.len() == 1 => {
                (&array.elements.first()?.value, true)
            }
            key => (key, false),
        };
        let (name, is_path) = match key {
            Expr::Path(path) => (canonical(tokens, *path), true),
            Expr::Literal(token) if tokens.kind(*token) == TokenKind::String => {
                let value = string_value(tokens.text(*token));
                (String::from_utf8_lossy(&value).into_owned(), false)
            }
            _ => return None,
        };
        Some(Key {
            name,
            brackets,
            is_path,
            span: key.span(tokens),
        })
    }

    pub(super) fn entry(
        &mut self,
        goal: Goal<'_>,
        message: &mut Message,
        field: &FieldExpr,
        depth: usize,
    ) {
        let tokens = self.tokens();
        let (Some(member), Some(key), Some(value)) = (
            self.keyed(goal, message.ty, field),
            &field.key,
            &field.value,
        ) else {
            return;
        };
        let goal = Goal {
            member,
            ty: self.element(member),
            text: true,
            ..goal
        };
        let found = self.slot(message, member);
        let old = found.and_then(|at| message.slots.get(at));
        let is_message = matches!(goal.ty, Found::Symbol(ty) if ty.kind == SymbolKind::Message);
        if let Some(old) = old.map(|old| old.member)
            && !self.program.is_repeated(member)
            && (old != member || !is_message)
        {
            self.set_again(key.span(tokens), member, old, false);
            self.value(goal, value, &mut Vec::new(), depth + 1);
            return;
        }
        let mut items = Vec::new();
        if !self.value(goal, value, &mut items, depth + 1) {
            return;
        }
        let whole = field.span(tokens).unwrap_or_else(|| value.span(tokens));
        let key = key.span(tokens);
        let mark = Mark {
            key,
            name: key,
            value: key,
            whole,
            full: whole,
        };
        message.add(member, items, mark, false);
    }

    fn keyed(&mut self, goal: Goal<'_>, ty: Symbol, field: &FieldExpr) -> Option<Symbol> {
        let tokens = self.tokens();
        let owner = self.program.full_name(ty);
        let whole = field.span(tokens)?;
        let unresolved = format!("cannot resolve message field name for `{owner}`");
        let Some(key) = self.key(field) else {
            if !matches!(field.key, Some(Expr::Array(_))) {
                self.issue(whole, unresolved);
            }
            return None;
        };
        let own = field.key.as_ref()?.span(tokens);
        if key.name.contains('/') && key.is_path {
            if owner != "google.protobuf.Any" {
                self.issue(own, "unexpected `Any` type URL");
            }
            return None;
        }
        let direct = self.field(ty, &key.name);
        let member = if let Some(member) = direct.filter(|_| !key.brackets) {
            member
        } else {
            if key.is_path && !key.brackets && key.name.starts_with('(') {
                return None;
            }
            let found = goal.option.keys.get(&key.span.start).copied();
            let found = found.unwrap_or_else(|| {
                let program = self.program;
                let found = program.resolve(
                    self.at,
                    self.linked,
                    &goal.option.scope,
                    &key.name,
                    key.span,
                );
                found.0
            });
            match found {
                Found::Unknown => return None,
                Found::Symbol(symbol)
                    if matches!(symbol.kind, SymbolKind::Field | SymbolKind::Extension) =>
                {
                    symbol
                }
                Found::Symbol(_) => {
                    self.issue(own, "mismatched types");
                    return None;
                }
                _ => {
                    if let Some(member) = direct {
                        member
                    } else {
                        self.issue(whole, unresolved);
                        return None;
                    }
                }
            }
        };
        if self.may_extend(member, ty) && self.has_unknown_owner(member) {
            return None;
        }
        if container(self.links, self.program, member) != Some(ty) {
            self.issue(own, "mismatched types");
            return None;
        }
        let is_extension = member.kind == SymbolKind::Extension;
        let full_name = self.program.full_name(member);
        let wrong = !is_extension && key.name != crate::buf::names::last_name(full_name);
        if !key.is_path || key.brackets != is_extension || wrong {
            let noun = member.kind.noun();
            self.issue(own, format!("{noun} `{full_name}` referenced incorrectly"));
        }
        self.in_message_set(member, own);
        Some(member)
    }

    fn bits(&mut self, goal: Goal<'_>, value: &Expr) -> Option<Item> {
        let tokens = self.tokens();
        match value {
            Expr::Literal(token) => self.literal(goal, value, tokens.kind(*token), value),
            Expr::Path(path) => self.ident(goal, value, *path, false),
            Expr::Prefixed(prefixed) => match prefixed.expr.as_ref()? {
                inner @ Expr::Literal(token) => {
                    self.literal(goal, value, tokens.kind(*token), inner)
                }
                Expr::Path(path) => self.ident(goal, value, *path, true),
                _ => {
                    self.mismatch(value);
                    None
                }
            },
            _ => None,
        }
    }

    fn literal(
        &mut self,
        goal: Goal<'_>,
        value: &Expr,
        kind: TokenKind,
        literal: &Expr,
    ) -> Option<Item> {
        let tokens = self.tokens();
        let negative = !std::ptr::eq(value, literal);
        let scalar = match goal.ty {
            Found::Scalar(keyword) => Some(keyword),
            Found::Symbol(ty) if ty.kind == SymbolKind::Enum => Some(Keyword::Int32),
            _ => None,
        };
        let Expr::Literal(token) = literal else {
            return None;
        };
        let text = tokens.text(*token);
        let is_text = matches!(scalar, Some(Keyword::String | Keyword::Bytes));
        if kind == TokenKind::String {
            if !is_text {
                self.mismatch(value);
                return None;
            }
            if negative {
                self.mismatch(literal);
            }
            return Some(Item::Text(crate::buf::unit::bytes_of(tokens, *token)));
        }
        let number = Number::parse(text);
        let whole = integer_of(tokens, value);
        if is_float(scalar) {
            if !number.is_float && (text.starts_with("0x") || text.starts_with("0X")) {
                self.issue(
                    literal.span(tokens),
                    "unsupported base for floating-point literal",
                );
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "the option holds a floating-point number"
            )]
            let float = whole.map_or_else(
                || float_of(text) * if negative { -1.0 } else { 1.0 },
                |whole| whole as f64,
            );
            return Some(Item::Float(float));
        }
        let Some(keyword) = scalar.filter(|word| !is_text && *word != Keyword::Bool) else {
            self.mismatch(value);
            return None;
        };
        if number.is_float {
            self.mismatch(value);
            return None;
        }
        let (low, high) = bounds(keyword);
        match whole.filter(|number| (low..=high).contains(number) && !(negative && low == 0)) {
            Some(number) if matches!(goal.ty, Found::Symbol(_)) => Some(Item::Enum(number)),
            Some(number) => Some(Item::Int(number)),
            None => {
                let name = match goal.ty {
                    Found::Symbol(ty) => self.program.full_name(ty),
                    _ => keyword.as_str(),
                };
                let text = format!("literal out of range for `{name}`");
                self.issue(value.span(tokens), text);
                None
            }
        }
    }

    fn enum_value(&self, ty: Symbol, name: &str) -> Option<i128> {
        let unit = self.program.units.get(ty.unit)?;
        let member = self.field(ty, name)?;
        let value = unit.members.get(member.at)?.def?.value.as_ref()?;
        Some(integer_of(unit.tokens(), value).unwrap_or_default())
    }

    fn ident(&mut self, goal: Goal<'_>, value: &Expr, path: Path, negative: bool) -> Option<Item> {
        let tokens = self.tokens();
        let span = path.span(tokens);
        let text = tokens.slice(span);
        if let Found::Symbol(ty) = goal.ty
            && ty.kind == SymbolKind::Enum
            && let Some(number) = self.enum_value(ty, text)
        {
            if negative {
                self.issue(span, "mismatched types");
            }
            return Some(Item::Enum(if negative { -number } else { number }));
        }
        let scalar = match goal.ty {
            Found::Scalar(keyword) => Some(keyword),
            _ => None,
        };
        let sign = if negative { -1.0 } else { 1.0 };
        match path.keyword(tokens) {
            Some(Keyword::Max) => {
                self.issue(span, "`max` outside of range end");
                return None;
            }
            Some(word @ (Keyword::True | Keyword::False)) => {
                if scalar != Some(Keyword::Bool) {
                    self.mismatch(value);
                    return None;
                }
                if negative {
                    self.issue(span, "mismatched types");
                }
                return Some(Item::Bool(word == Keyword::True));
            }
            Some(word @ (Keyword::Inf | Keyword::Nan)) => {
                if !is_float(scalar) {
                    self.mismatch(value);
                    return None;
                }
                let float = if word == Keyword::Inf {
                    f64::INFINITY
                } else {
                    f64::NAN
                };
                return Some(Item::Float(float * sign));
            }
            _ => {}
        }
        let lower = text.to_ascii_lowercase();
        if scalar == Some(Keyword::Bool) && matches!(text, "False" | "f" | "True" | "t") {
            if !goal.text {
                let text = "non-canonical `bool` literal outside of message expression";
                self.issue(span, text);
                return None;
            }
            return Some(Item::Bool(matches!(text, "True" | "t")));
        }
        if is_float(scalar) && matches!(lower.as_str(), "inf" | "infinity" | "nan") {
            if !goal.text {
                let text = "non-canonical floating-point literal outside of message expression";
                self.issue(span, text);
                return None;
            }
            let float = if lower == "nan" {
                f64::NAN
            } else {
                f64::INFINITY
            };
            return Some(Item::Float(float * sign));
        }
        self.reference(goal, value, path);
        None
    }

    fn reference(&mut self, goal: Goal<'_>, value: &Expr, path: Path) {
        let tokens = self.tokens();
        let span = path.span(tokens);
        let found = self.lookup(&goal.option.scope, &canonical(tokens, path), span);
        match found {
            Found::Symbol(symbol) => {
                let owner = container(self.links, self.program, symbol);
                if symbol.kind == SymbolKind::EnumValue
                    && owner.map(|owner| (owner.unit, owner.at)) == goal_type(goal.ty)
                {
                    self.issue(span, "qualified enum value reference");
                } else {
                    self.mismatch(value);
                }
            }
            Found::Scalar(_) => {
                self.mismatch(value);
            }
            Found::Missing | Found::Unknown => {}
        }
    }
}
