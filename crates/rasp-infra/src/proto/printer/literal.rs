/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::token::{Span, TokenId, Tokens};
use super::super::tree::{Array, Dict, Expr, FieldExpr, Item};
use super::super::trivia::Scope;
use super::{Context, Gap, Printer};

fn is_nested(value: Option<&Expr>) -> bool {
    matches!(value, Some(Expr::Array(_) | Expr::Dict(_)))
}

fn blank_line_between(tokens: &Tokens<'_>, before: &FieldExpr, after: &FieldExpr) -> bool {
    let (Some(before), Some(after)) = (before.span(tokens), after.span(tokens)) else {
        return false;
    };
    let between = tokens.slice(Span {
        start: before.end,
        end: after.start,
    });
    let mut lines = between.split('\n').skip(1).peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_some() && line.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
            return true;
        }
    }
    false
}

impl<'a> Printer<'_, 'a> {
    fn close_literal(&mut self, outer: Context, close: impl FnOnce(&mut Self)) {
        self.context.comments.line_to_block = outer.comments.line_to_block;
        if outer.comments.line_to_block {
            self.context.comments.trailing_on_new_line = false;
        }
        close(self);
    }

    pub(super) fn open_broken(&mut self, open: TokenId, gap: Gap) {
        let trailing = self.token_without_trailing(open, gap);
        let (inline, _) = trailing.split_after_comment(self.tokens);
        let saved = self.context;
        self.context.comments.trailing_on_new_line = false;
        self.trailing(inline);
        self.context = saved;
    }

    pub(super) fn open_rest(&mut self, open: TokenId) {
        let trailing = self.commented_trailing(open);
        let (_, rest) = trailing.split_after_comment(self.tokens);
        self.trailing(rest);
    }

    pub(super) fn separator(&mut self, comma: Option<TokenId>) {
        let saved = self.context;
        self.context.comments.trailing_on_new_line = false;
        self.optional(comma, Gap::Inline);
        self.context = saved;
    }

    pub(super) fn array(&mut self, array: &Array, gap: Gap) {
        let outer = self.context;
        self.context.comments.line_to_block = false;
        self.context.indent_strings = false;
        let (open, close) = self.tokens.ends(array.brackets);
        let scope = self.trivia.take_scope(Some(open));
        let elements = &array.elements;
        let broken = scope.has_comments(self.tokens)
            || self.scope_has_comments(open)
            || elements.len() > 1
            || elements.iter().any(|item| is_nested(Some(&item.value)));
        if broken {
            self.broken_array(elements, &scope, (open, close), gap, outer);
        } else {
            self.token(open, gap);
            if let Some(item) = elements.first() {
                self.grouped(|printer| {
                    printer.hold(scope.slot(0));
                    printer.expr(&item.value, Gap::None);
                    printer.hold(scope.slot(1));
                });
            }
            self.close_literal(outer, |printer| printer.token(close, Gap::None));
        }
        self.context = outer;
    }

    fn broken_array(
        &mut self,
        elements: &[Item<Expr>],
        scope: &Scope,
        (open, close): (TokenId, TokenId),
        gap: Gap,
        outer: Context,
    ) {
        let comments = self.close_comments(close);
        self.context.comments.trailing_on_new_line = true;
        self.context.comments.pair_leading = true;
        self.open_broken(open, gap);
        self.indented(|printer| {
            printer.open_rest(open);
            let mut comma = None;
            for (index, item) in elements.iter().enumerate() {
                printer.separator(comma);
                printer.hold(scope.slot(index));
                let saved = printer.context;
                printer.context.path_is_value = true;
                printer.expr(&item.value, scope.gap_before(index));
                printer.context = saved;
                comma = item.delimiter;
            }
            printer.hold(scope.slot(elements.len()));
            printer.before_close(&comments, scope);
        });
        self.close_literal(outer, |printer| {
            printer.close(close, printer.tokens.text(close), &comments);
        });
    }

    pub(super) fn dict(&mut self, dict: &Dict, gap: Gap) {
        let outer = self.context;
        self.context.comments.line_to_block = false;
        self.context.indent_strings = false;
        let (open, close) = self.tokens.ends(dict.braces);
        let scope = self.trivia.take_scope(Some(open));
        let fields = &dict.fields;
        let texts = if self.tokens.is(dict.braces, Keyword::Angles) {
            ("{", "}")
        } else {
            (self.tokens.text(open), self.tokens.text(close))
        };
        let broken = scope.has_comments(self.tokens)
            || self.scope_has_comments(open)
            || fields.len() > 1
            || fields
                .iter()
                .any(|item| is_nested(item.value.value.as_ref()));
        if broken {
            self.broken_dict(dict, &scope, texts, gap, outer);
        } else {
            self.token_as(open, gap, texts.0);
            if let Some(item) = fields.first() {
                self.grouped(|printer| {
                    printer.hold(scope.slot(0));
                    printer.field(&item.value, Gap::None);
                    printer.elided(item.delimiter);
                    printer.hold(scope.slot(1));
                });
            }
            self.close_literal(outer, |printer| {
                printer.token_as(close, Gap::None, texts.1);
            });
        }
        self.context = outer;
    }

    fn broken_dict(
        &mut self,
        dict: &Dict,
        scope: &Scope,
        texts: (&'a str, &'a str),
        gap: Gap,
        outer: Context,
    ) {
        let (open, close) = self.tokens.ends(dict.braces);
        let comments = self.close_comments(close);
        self.context.comments.trailing_on_new_line = true;
        self.context.comments.pair_leading = false;
        let trailing = self.open_as(open, gap, texts.0);
        self.indented(|printer| {
            if !trailing.is_empty() {
                printer.hold(trailing);
                printer.flush(Gap::Newline);
            }
            let mut previous = None;
            for (index, item) in dict.fields.iter().enumerate() {
                printer.hold(scope.slot(index));
                let blank = previous.is_some_and(|previous| {
                    scope.blank_before(index)
                        || blank_line_between(printer.tokens, previous, &item.value)
                });
                printer.broken_field(item, if blank { Gap::Blankline } else { Gap::Newline });
                previous = Some(&item.value);
            }
            printer.hold(scope.slot(dict.fields.len()));
            if !comments.comments.is_empty() {
                printer.comments_before_close(comments.comments, scope.blank_before_close);
            } else if printer.pending_has_comments() {
                printer.flush(Gap::Newline);
            }
        });
        self.close_literal(outer, |printer| printer.close(close, texts.1, &comments));
    }

    fn broken_field(&mut self, item: &Item<FieldExpr>, gap: Gap) {
        let saved = self.context;
        let nested = is_nested(item.value.value.as_ref());
        if nested {
            self.context.comments.line_to_block = true;
        }
        self.field(&item.value, gap);
        if nested {
            self.context.comments.trailing_on_new_line = false;
        }
        self.elided(item.delimiter);
        self.context = saved;
    }

    fn elided(&mut self, separator: Option<TokenId>) {
        if let Some(attached) = separator.and_then(|token| self.trivia.token(token)) {
            self.trailing(attached.leading);
            self.trailing(attached.trailing);
        }
    }
}
