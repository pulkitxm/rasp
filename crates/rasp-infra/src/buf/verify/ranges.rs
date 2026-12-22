/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{HashMap, HashSet};

use super::super::link::{Found, SymbolKind};
use super::super::names::scope_of;
use super::super::option::{Place, allows_alias, is_true};
use super::super::unit::{Edition, MemberKind, Unit, canonical, integer_of};
use super::Verifier;
use crate::proto::tree::{Decl, Expr, Path};
use crate::proto::{Keyword, Span, TokenKind, Tokens};

const MAX_FIELD: i128 = (1 << 29) - 1;
const MAX_SET: i128 = (1 << 31) - 2;
const MAX_ENUM: i128 = (1 << 31) - 1;
const MIN_ENUM: i128 = -(1 << 31);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::buf) enum Numbers {
    Field,
    Set,
    Enum,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Tags {
    pub(super) first: i128,
    pub(super) last: i128,
    span: Span,
    pub(super) extensions: bool,
    pub(super) decl: usize,
}

enum Number {
    Good(i128),
    Bad(Span, String),
    Skip,
}

impl Numbers {
    pub(in crate::buf) fn is_field(number: i128, set: bool) -> bool {
        let kind = if set { Self::Set } else { Self::Field };
        kind.holds(number, false)
    }

    fn max(self) -> i128 {
        match self {
            Self::Field => MAX_FIELD,
            Self::Set => MAX_SET,
            Self::Enum => MAX_ENUM,
        }
    }

    fn noun(self) -> &'static str {
        if self == Self::Enum {
            "enum value"
        } else {
            "field number"
        }
    }

    fn holds(self, number: i128, bound: bool) -> bool {
        match self {
            Self::Enum => (MIN_ENUM..=MAX_ENUM).contains(&number),
            Self::Set => (0..=MAX_SET).contains(&number),
            Self::Field => {
                (1..=MAX_FIELD).contains(&number) && (bound || !(19000..=19999).contains(&number))
            }
        }
    }

    fn read(self, tokens: &Tokens<'_>, expr: &Expr, bound: bool, max: bool) -> Number {
        let span = expr.span(tokens);
        if let Expr::Path(path) = expr {
            return match path.keyword(tokens) {
                Some(Keyword::Max) if max => Number::Good(self.max()),
                Some(Keyword::Max) => Number::Bad(span, "`max` outside of range end".to_owned()),
                _ => Number::Skip,
            };
        }
        let literal = match expr {
            Expr::Prefixed(prefixed) => prefixed.expr.as_ref(),
            expr => Some(expr),
        };
        let Some(Expr::Literal(token)) = literal else {
            return match literal {
                Some(Expr::Array(_) | Expr::Dict(_)) => {
                    Number::Bad(span, "mismatched types".to_owned())
                }
                _ => Number::Skip,
            };
        };
        let inner = tokens.span(*token);
        let number = crate::proto::Number::parse(tokens.text(*token));
        if tokens.kind(*token) == TokenKind::Number && !number.is_valid() && !number.is_float {
            return if self.holds(0, bound) {
                Number::Good(0)
            } else {
                Number::Bad(inner, self.outside())
            };
        }
        let Some(number) = integer_of(tokens, expr) else {
            let float = tokens.kind(*token) == TokenKind::Number
                && crate::proto::Number::parse(tokens.text(*token)).is_float;
            return if float || tokens.kind(*token) == TokenKind::String {
                Number::Bad(span, "mismatched types".to_owned())
            } else {
                Number::Bad(span, self.outside())
            };
        };
        if self.holds(number, bound) {
            Number::Good(number)
        } else {
            Number::Bad(if number < 0 { span } else { inner }, self.outside())
        }
    }

    fn outside(self) -> String {
        match self {
            Self::Field => "field number out of range".to_owned(),
            Self::Set => "literal out of range for message set extension number".to_owned(),
            Self::Enum => "literal out of range for `int32`".to_owned(),
        }
    }
}

pub(in crate::buf) fn is_set(
    unit: &Unit<'_>,
    options: &[super::super::option::OptionUse<'_>],
    at: usize,
) -> bool {
    let tokens = unit.tokens();
    options.iter().any(|option| {
        option.place == Place::Type(at)
            && option
                .path
                .ident(tokens)
                .is_some_and(|name| tokens.text(name) == "message_set_wire_format")
            && is_true(tokens, option.value)
    })
}

impl Verifier<'_, '_> {
    fn number(
        &mut self,
        kind: Numbers,
        expr: &Expr,
        (bound, max): (bool, bool),
        scope: &str,
    ) -> Option<i128> {
        match kind.read(self.tokens(), expr, bound, max) {
            Number::Good(number) => Some(number),
            Number::Bad(span, message) => {
                self.issue(span, message);
                None
            }
            Number::Skip => {
                if let Expr::Path(path) = expr {
                    self.named_number(*path, scope);
                }
                None
            }
        }
    }

    fn named_number(&mut self, path: Path, scope: &str) {
        let tokens = self.tokens();
        let span = path.span(tokens);
        if let Some(Keyword::True | Keyword::False | Keyword::Inf | Keyword::Nan) =
            path.keyword(tokens)
        {
            self.issue(span, "mismatched types");
            return;
        }
        let name = canonical(tokens, path);
        let (found, issues) = self
            .program
            .resolve(self.at, self.linked, scope, &name, span);
        self.issues.extend(issues);
        if matches!(found, Found::Scalar(_) | Found::Symbol(_)) {
            self.issue(span, "mismatched types");
        }
    }

    pub(super) fn ranges(&mut self) {
        let unit = self.unit;
        for (at, ty) in unit.types.iter().enumerate() {
            if ty.map_field.is_some() {
                continue;
            }
            let kind = if ty.is_enum {
                Numbers::Enum
            } else if is_set(unit, &self.linked.options, at) {
                Numbers::Set
            } else {
                Numbers::Field
            };
            self.overlaps(at, kind);
        }
        for (extend, found) in unit.extends.iter().zip(&self.linked.extendees) {
            let Found::Symbol(symbol) = found else {
                for member in &extend.members {
                    self.member_number(*member, Numbers::Field);
                }
                continue;
            };
            if symbol.kind != SymbolKind::Message {
                continue;
            }
            let (Some(owner), Some(Some(linked))) = (
                self.program.units.get(symbol.unit),
                self.links.get(symbol.unit),
            ) else {
                continue;
            };
            let set = is_set(owner, &linked.options, symbol.at);
            let kind = if set { Numbers::Set } else { Numbers::Field };
            let tags = tags(owner, symbol.at, kind);
            let fields = fields(owner, symbol.at);
            for member in &extend.members {
                let Some((number, span)) = self.member_number(*member, kind) else {
                    continue;
                };
                let mut holding = tags
                    .iter()
                    .filter(|tags| (tags.first..=tags.last).contains(&number));
                if holding.clone().any(|tags| tags.extensions) {
                    continue;
                }
                let text = if holding.next().is_some() {
                    format!("use of reserved field number `{number}`")
                } else if fields.contains_key(&number) {
                    format!("field number `{number}` used more than once")
                } else {
                    format!("extension with unreserved number `{number}`")
                };
                self.issue(span, text);
            }
        }
    }

    fn member_number(&mut self, at: usize, kind: Numbers) -> Option<(i128, Span)> {
        let member = self.unit.members.get(at)?;
        let value = member.def?.value.as_ref()?;
        let scope = scope_of(&member.full_name);
        let number = self.number(kind, value, (false, false), scope)?;
        Some((number, value.span(self.tokens())))
    }

    pub(super) fn extensions_allowed(&mut self) {
        let unit = self.unit;
        for (at, ty) in unit.types.iter().enumerate() {
            if ty.map_field.is_some() {
                continue;
            }
            self.reserved(at);
            if unit.edition == Edition::Proto3 {
                let ranges = range_exprs(unit, at).into_iter();
                for (expr, _, _) in ranges.filter(|(_, extensions, _)| *extensions) {
                    let span = expr.span(self.tokens());
                    self.issue(span, "extension range in \"proto3\"");
                }
            }
        }
    }

    fn reserved(&mut self, at: usize) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(ty) = unit.types.get(at) else { return };
        let mut names: HashMap<String, (Span, usize)> = HashMap::new();
        let mut order = Vec::new();
        for decl in ty.def.body.iter().flat_map(|body| &body.decls) {
            let Decl::Range(range) = decl else { continue };
            for item in &range.ranges {
                if let Some(name) = self.reserved_name(&item.value) {
                    let span = item.value.span(tokens);
                    let (_, count) = names.entry(name.clone()).or_insert_with(|| {
                        order.push(name);
                        (span, 0)
                    });
                    *count += 1;
                }
            }
        }
        for name in order {
            let Some((span, count)) = names.get(&name) else {
                continue;
            };
            let members = ty.members.iter().filter_map(|at| unit.members.get(*at));
            let member = members.clone().find(|member| member.name == name);
            if let Some(member) = member
                && let Some(def) = member.def.and_then(|def| def.name)
            {
                let noun = if member.kind == MemberKind::EnumValue {
                    "enum value"
                } else {
                    "message field"
                };
                self.issue(def.span(tokens), format!("use of reserved {noun} name"));
            }
            if *count > 1 {
                let what = if ty.is_enum {
                    "enum value"
                } else {
                    "message field name"
                };
                self.issue(*span, format!("{what} `{name}` reserved more than once"));
            }
        }
    }

    fn overlaps(&mut self, at: usize, kind: Numbers) {
        let unit = self.unit;
        let tokens = self.tokens();
        let Some(ty) = unit.types.get(at) else { return };
        for (expr, _, _) in range_exprs(unit, at) {
            if let Expr::Range(range) = expr {
                let first = self.number(kind, &range.start, (true, false), &ty.full_name);
                let last = range
                    .end
                    .as_ref()
                    .and_then(|end| self.number(kind, end, (true, true), &ty.full_name));
                if let (Some(first), Some(last)) = (first, last)
                    && first > last
                {
                    let text = "empty reserved range %!v(MISSING) %!v(MISSING)";
                    self.issue(expr.span(tokens), text);
                }
            } else {
                self.number(kind, expr, (true, false), &ty.full_name);
            }
        }
        let tags = tags(unit, at, kind);
        let noun = kind.noun();
        for (index, second) in tags.iter().enumerate() {
            let mut before = tags.iter().take(index);
            if before.any(|first| first.first <= second.last && second.first <= first.last) {
                self.issue(second.span, format!("overlapping {noun} ranges"));
            }
        }
        let alias = allows_alias(tokens, &self.linked.options, at);
        let mut seen = HashSet::new();
        for member in &ty.members {
            let Some((number, span)) = self.member_number(*member, kind) else {
                continue;
            };
            if tags
                .iter()
                .any(|tags| (tags.first..=tags.last).contains(&number))
            {
                self.issue(span, format!("use of reserved {noun} `{number}`"));
            } else if !seen.insert(number) && !alias {
                self.issue(span, format!("{noun} `{number}` used more than once"));
            }
        }
    }
}

fn range_exprs<'a>(unit: &Unit<'a>, at: usize) -> Vec<(&'a Expr, bool, usize)> {
    let tokens = unit.tokens();
    let mut output = Vec::new();
    let Some(ty) = unit.types.get(at) else {
        return output;
    };
    let def = ty.def;
    for extensions in [false, true] {
        let decls = def.body.iter().flat_map(|body| &body.decls);
        for (index, decl) in decls.enumerate() {
            let Decl::Range(range) = decl else { continue };
            if range.is_reserved(tokens) == extensions {
                continue;
            }
            for item in &range.ranges {
                let named = match &item.value {
                    Expr::Path(path) => path.ident(tokens).is_some(),
                    Expr::Literal(token) => tokens.kind(*token) == TokenKind::String,
                    _ => false,
                };
                if !named {
                    output.push((&item.value, extensions, index));
                }
            }
        }
    }
    output
}

pub(super) fn tags(unit: &Unit<'_>, at: usize, kind: Numbers) -> Vec<Tags> {
    let tokens = unit.tokens();
    let read = |expr: &Expr, max| match kind.read(tokens, expr, true, max) {
        Number::Good(number) => Some(number),
        Number::Bad(..) | Number::Skip => None,
    };
    range_exprs(unit, at)
        .into_iter()
        .filter_map(|(expr, extensions, decl)| {
            let (first, last) = match expr {
                Expr::Range(range) => {
                    (read(&range.start, false)?, read(range.end.as_ref()?, true)?)
                }
                expr => {
                    let number = read(expr, false)?;
                    (number, number)
                }
            };
            (first <= last).then(|| Tags {
                first,
                last,
                span: expr.span(tokens),
                extensions,
                decl,
            })
        })
        .collect()
}

pub(in crate::buf) fn fields(unit: &Unit<'_>, at: usize) -> HashMap<i128, usize> {
    let tokens = unit.tokens();
    let members = unit.types.get(at).into_iter().flat_map(|ty| &ty.members);
    members
        .filter_map(|member| {
            let value = unit.members.get(*member)?.def?.value.as_ref()?;
            Some((integer_of(tokens, value)?, *member))
        })
        .collect()
}
