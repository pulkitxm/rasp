/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::noun::Noun;
use super::super::token::TokenKind;
use super::super::tree::{Expr, Range};
use super::{Checker, Parent};

fn is_ident(name: &[u8]) -> bool {
    let word = |b: &u8| *b == b'_' || b.is_ascii_alphanumeric();
    name.first().is_some_and(|b| !b.is_ascii_digit()) && name.iter().all(word)
}

impl<'f> Checker<'f> {
    pub(super) fn range(&mut self, parent: Parent<'f>, range: &Range) {
        let reserved = range.is_reserved(self.tokens);
        let within = if reserved {
            Noun::Reserved
        } else {
            Noun::Extensions
        };
        let nested = matches!(parent.noun, Noun::Message | Noun::Group)
            || (reserved && parent.noun == Noun::Enum);
        if !nested {
            self.bad_nest(range.span(self.tokens), within, parent.noun);
            return;
        }
        if let Some(options) = &range.options {
            if reserved {
                self.has_options(within, options.span(self.tokens));
            } else {
                self.compact_options(options);
            }
        }
        let mut names: Vec<&Expr> = Vec::new();
        let mut tags: Vec<&Expr> = Vec::new();
        for item in &range.ranges {
            let expr = &item.value;
            match expr {
                Expr::Path(_) if reserved => {
                    names.push(expr);
                    if !self.syntax().is_edition() {
                        let message =
                            format!("cannot use {}s in {within} in syntax mode", Noun::Ident);
                        self.other(expr.span(self.tokens), message);
                    }
                }
                Expr::Path(_) => {}
                Expr::Literal(token) if self.tokens.kind(*token) == TokenKind::String => {
                    if reserved {
                        names.push(expr);
                        let name = self.string(*token);
                        self.reserved_name(parent, expr, &name);
                    } else {
                        let span = expr.span(self.tokens);
                        self.unexpected(span, Noun::String, within.within());
                    }
                }
                Expr::Literal(_) | Expr::Prefixed(_) | Expr::Range(_) => tags.push(expr),
                Expr::Array(_) | Expr::Dict(_) | Expr::Field(_) => {
                    let got = Noun::of_expr(self.tokens, expr);
                    self.unexpected(expr.span(self.tokens), got, within.within());
                }
            }
        }
        self.mixed(&names, &tags);
    }

    fn reserved_name(&mut self, parent: Parent<'f>, expr: &Expr, name: &[u8]) {
        let span = expr.span(self.tokens);
        if self.syntax().is_edition() {
            self.other(
                span,
                "cannot use string literals in reserved range in editions mode",
            );
        } else if !is_ident(name) {
            let what = if parent.noun == Noun::Enum {
                Noun::EnumValue
            } else {
                Noun::Field
            };
            self.other(
                span,
                format!("reserved {what} name is not a valid identifier"),
            );
        }
    }

    fn mixed(&mut self, names: &[&Expr], tags: &[&Expr]) {
        let (Some(name), Some(tag)) = (names.first(), tags.first()) else {
            return;
        };
        let name = name.span(self.tokens);
        let tag = tag.span(self.tokens);
        let swap =
            names.len() > tags.len() || (names.len() == tags.len() && name.start < tag.start);
        let least = if swap { tag } else { name };
        self.error(least, "cannot mix tags and names in reserved range");
    }
}
