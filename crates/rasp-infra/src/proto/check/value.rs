/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::{Noun, Place};
use super::super::number::Number;
use super::super::token::{Span, TokenId, TokenKind};
use super::super::tree::{CompactOptions, Dict, Expr, FieldExpr, Path};
use super::Checker;
use super::path::Limits;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Container {
    None,
    Array,
    Field,
}

impl Checker<'_> {
    pub(super) fn compact_options(&mut self, options: &CompactOptions) {
        if options.entries.is_empty() {
            let message = format!("{} cannot be empty", Noun::CompactOptions);
            self.error(options.span(self.tokens), message);
        }
        for item in &options.entries {
            self.option_entry(item.value.path, Some(&item.value.value));
        }
    }

    pub(super) fn option_entry(&mut self, path: Path, value: Option<&Expr>) {
        let limits = Limits {
            extensions: true,
            ..Limits::default()
        };
        self.path(Noun::Option.within(), path, limits);
        if let Some(value) = value {
            self.value(value, Container::None, Noun::OptionValue.within());
        }
    }

    pub(super) fn value(&mut self, value: &Expr, container: Container, place: Place) {
        let span = value.span(self.tokens);
        match value {
            Expr::Literal(token) => self.literal(*token),
            Expr::Path(_) | Expr::Prefixed(_) => {}
            Expr::Array(_)
                if container == Container::None && place.subject == Noun::OptionValue =>
            {
                self.unexpected(span, Noun::Array, place);
            }
            Expr::Array(_) if container == Container::Array => {
                let what = Noun::Array;
                self.error(span, format!("nested {what}s are not allowed"));
            }
            Expr::Array(array) => {
                for item in &array.elements {
                    self.value(&item.value, Container::Array, place);
                }
            }
            Expr::Dict(dict) => self.dict(dict, container, place),
            Expr::Range(_) | Expr::Field(_) => {
                let got = Noun::of_expr(self.tokens, value);
                self.unexpected(span, got, place);
            }
        }
    }

    fn dict(&mut self, dict: &Dict, container: Container, place: Place) {
        let angles = matches!(self.tokens.keyword(dict.braces), Some(Keyword::Angles));
        if angles && container == Container::None {
            let message = format!("cannot use `<...>` for {} here", Noun::Dict);
            self.error(self.tokens.span(dict.braces), message);
        }
        for item in &dict.fields {
            let field = &item.value;
            if let Some(key) = &field.key {
                self.key(key);
            }
            self.missing_colon(field);
            if let Some(value) = &field.value {
                self.value(value, Container::Field, place);
            }
        }
    }

    fn key(&mut self, key: &Expr) {
        let span = key.span(self.tokens);
        match key {
            Expr::Literal(token) => self.literal(*token),
            Expr::Path(path) => {
                let first = path.components(self.tokens).next();
                if first.is_some_and(|first| first.extension(self.tokens).is_some()) {
                    let what = Noun::Dict;
                    let message = format!("cannot name extension field using `(...)` in {what}");
                    self.error(span, message);
                }
            }
            Expr::Array(array) => match array.elements.as_slice() {
                [item] => match &item.value {
                    Expr::Path(path) => self.bracketed_key(*path),
                    Expr::Literal(_) => {}
                    _ => self.unexpected(span, Noun::Array, Noun::DictField.within()),
                },
                [first, ..] if matches!(first.value, Expr::Literal(_)) => {}
                _ => self.unexpected(span, Noun::Array, Noun::DictField.within()),
            },
            _ => {
                let got = Noun::of_expr(self.tokens, key);
                self.unexpected(span, got, Noun::DictField.within());
            }
        }
    }

    fn bracketed_key(&mut self, path: Path) {
        let tokens = self.tokens;
        let slash = path.components(tokens).any(|component| {
            component
                .separator
                .is_some_and(|separator| tokens.is(separator, Keyword::Slash))
        });
        let (noun, limits) = if slash {
            let limits = Limits {
                slash: true,
                ..Limits::default()
            };
            (Noun::TypeUrl, limits)
        } else {
            (Noun::ExtensionName, Limits::default())
        };
        self.path(noun.within(), path, limits);
    }

    fn missing_colon(&mut self, field: &FieldExpr) {
        let (None, Some(Expr::Array(array))) = (field.colon, &field.value) else {
            return;
        };
        let element = array
            .elements
            .iter()
            .find(|item| !matches!(item.value, Expr::Dict(_)));
        if let Some(item) = element {
            let got = Noun::of_expr(self.tokens, &item.value);
            let span = item.value.span(self.tokens);
            self.unexpected(span, got, Noun::Array.within());
        }
    }

    fn literal(&mut self, token: TokenId) {
        let text = self.tokens.text(token);
        let span = self.tokens.span(token);
        if self.tokens.kind(token) == TokenKind::String {
            let prefix = text.find(['"', '\'']).unwrap_or_default();
            if prefix > 0 {
                let span = Span {
                    start: span.start,
                    end: span.start + prefix,
                };
                let message = format!("unrecognized prefix for {}", Noun::String);
                self.error(span, message);
            }
            return;
        }
        let number = Number::parse(text);
        if number.problem.is_some() {
            return;
        }
        let what = if number.is_float {
            Noun::Float
        } else {
            Noun::Int
        };
        let supported = match number.base {
            8 => number.prefix == 1,
            16 => !number.is_float,
            base => base == 10,
        };
        if !supported {
            self.error(span, format!("unsupported base for {what}"));
        } else if number.suffix > 0 && number.prefix > 0 {
            let mut suffix = span;
            suffix.start = span.end.saturating_sub(number.suffix);
            self.error(suffix, format!("unrecognized suffix for {what}"));
        } else if number.has_separators {
            self.error(span, format!("{what} contains underscores"));
        } else if number.exponent_base == 2 {
            self.error(span, format!("unsupported exponent for {what}"));
        }
    }
}
