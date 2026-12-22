/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::token::{Span, TokenId};
use super::super::tree::{Expr, FieldExpr, PrefixedExpr};
use super::{Gap, Printer};

impl Printer<'_, '_> {
    pub(super) fn optional_expr(&mut self, expr: Option<&Expr>, gap: Gap) {
        if let Some(expr) = expr {
            self.expr(expr, gap);
        }
    }

    pub(super) fn expr(&mut self, expr: &Expr, gap: Gap) {
        match expr {
            Expr::Literal(token) if self.tokens.is_leaf(*token) => self.token(*token, gap),
            Expr::Literal(token) => self.strings(*token),
            Expr::Path(path) => self.path(Some(*path), gap),
            Expr::Prefixed(prefixed) => self.prefixed(prefixed, gap),
            Expr::Range(range) => {
                self.expr(&range.start, gap);
                self.token(range.to, Gap::Space);
                self.optional_expr(range.end.as_ref(), Gap::Space);
            }
            Expr::Array(array) => self.array(array, gap),
            Expr::Dict(dict) => self.dict(dict, gap),
            Expr::Field(field) => self.field(field, gap),
        }
    }

    fn strings(&mut self, token: TokenId) {
        let (open, close) = self.tokens.ends(token);
        let between = Span {
            start: self.tokens.leaf_span(open).start,
            end: self.tokens.leaf_span(close).start,
        };
        let flat = !self.tokens.slice(between).contains('\n');
        let saved = self.context;
        self.context.comments.line_to_block = false;
        self.context.comments.trailing_on_new_line = flat;
        self.context.comments.pair_leading = false;
        let block = saved.indent_strings.then(|| self.doc.open_indent());
        self.string_parts(open, close);
        self.context = saved;
        if let Some(attached) = self.trivia.token(close) {
            self.trailing(attached.trailing);
        }
        if let Some(block) = block {
            self.doc.close(block);
        }
    }

    fn string_parts(&mut self, open: TokenId, close: TokenId) {
        let scope = self.trivia.take_scope(Some(open));
        self.token(open, Gap::Newline);
        let mut children = self.tokens.children(open);
        let mut count = 0;
        while let Some(part) = children.next(self.tokens) {
            self.hold(scope.slot(count));
            self.token(part, Gap::Newline);
            count += 1;
        }
        self.hold_slots(&scope, count);
        if let Some(attached) = self.trivia.token(close) {
            self.hold(attached.leading);
            self.flush(Gap::Newline);
        } else {
            self.gap(Gap::Newline);
        }
        self.doc.text(self.tokens.text(close));
    }

    fn prefixed(&mut self, prefixed: &PrefixedExpr, gap: Gap) {
        self.token(prefixed.prefix, gap);
        let Some(inner) = &prefixed.expr else { return };
        let first = match inner {
            Expr::Literal(token) => Some(*token),
            Expr::Path(path) => Some(path.start),
            _ => None,
        };
        let commented = first.is_some_and(|first| self.has_leading_comment(first));
        self.expr(inner, if commented { Gap::Space } else { Gap::None });
    }

    pub(super) fn field(&mut self, field: &FieldExpr, gap: Gap) {
        self.optional_expr(field.key.as_ref(), gap);
        if let Some(colon) = field.colon {
            let gap = self.gap_before_colon(field.key.as_ref(), colon);
            self.token(colon, gap);
        } else if field.key.is_some() && field.value.is_some() {
            self.doc.text(":");
        }
        let Some(value) = &field.value else { return };
        let saved = self.context;
        self.context.indent_strings = true;
        self.context.path_is_value = true;
        self.expr(value, if field.key.is_some() { Gap::Space } else { gap });
        self.context = saved;
    }

    fn gap_before_colon(&self, key: Option<&Expr>, colon: TokenId) -> Gap {
        let after_key = key.and_then(last_token).is_some_and(|token| {
            !self
                .commented_trailing(self.tokens.ends(token).1)
                .is_empty()
        });
        if after_key || self.has_leading_comment(colon) {
            Gap::Space
        } else {
            Gap::Inline
        }
    }
}

fn last_token(expr: &Expr) -> Option<TokenId> {
    match expr {
        Expr::Path(path) => Some(path.end),
        Expr::Literal(token) => Some(*token),
        Expr::Prefixed(prefixed) => prefixed.expr.as_ref().and_then(last_token),
        Expr::Array(array) => Some(array.brackets),
        Expr::Dict(dict) => Some(dict.braces),
        Expr::Range(_) | Expr::Field(_) => None,
    }
}
