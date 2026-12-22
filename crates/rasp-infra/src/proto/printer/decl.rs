/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::token::TokenId;
use super::super::tree::{
    Body, Decl, Def, DefKind, Import, Package, Range, Signature, Syntax, Type, TypeList,
};
use super::super::trivia::Scope;
use super::order::{Placed, Rank, in_source_order, rank, sorted};
use super::{Gap, Printer, When};
use crate::limit;

impl Printer<'_, '_> {
    pub(super) fn file(&mut self, decls: &[Decl], scope: &Scope) {
        let placed = sorted(self.tokens, decls);
        self.decls(&placed, scope, true);
        let comments = self.pending_has_comments();
        self.flush(if comments && scope.blank_before_close {
            Gap::Blankline
        } else {
            Gap::Newline
        });
    }

    fn decls(&mut self, placed: &[Placed<'_>], scope: &Scope, top: bool) {
        let mut slot = 0;
        let mut previous = None;
        for placed in placed {
            if limit::step() {
                return;
            }
            while slot <= placed.source {
                self.hold(scope.slot(slot));
                slot += 1;
            }
            let rank = rank(placed.decl);
            let blank = match previous {
                None => {
                    self.decl(placed.decl, if top { Gap::None } else { Gap::Newline });
                    previous = Some(rank);
                    continue;
                }
                Some(previous) if top => {
                    let header = matches!(rank, Rank::Import | Rank::Option);
                    (previous != rank && header)
                        || (previous == Rank::Syntax && rank != Rank::Package)
                        || (!header && scope.blank_before(placed.source))
                }
                Some(_) => scope.blank_before(placed.source),
            };
            self.decl(
                placed.decl,
                if blank { Gap::Blankline } else { Gap::Newline },
            );
            previous = Some(rank);
        }
        self.hold_slots(scope, slot);
    }

    fn decl(&mut self, decl: &Decl, gap: Gap) {
        match decl {
            Decl::Empty(token) => self.empty(*token, gap),
            Decl::Syntax(decl) => self.syntax(decl, gap),
            Decl::Package(decl) => self.package(decl, gap),
            Decl::Import(decl) => self.import(decl, gap),
            Decl::Range(decl) => self.range(decl, gap),
            Decl::Body(body) => self.body(body),
            Decl::Def(def) => self.def(def, gap),
        }
    }

    fn empty(&mut self, token: TokenId, gap: Gap) {
        if let Some(attached) = self.trivia.token(token) {
            self.hold(attached.leading);
            self.flush(gap);
            self.trailing(attached.trailing);
        }
    }

    fn syntax(&mut self, decl: &Syntax, gap: Gap) {
        self.token(decl.keyword, gap);
        self.optional(decl.equals, Gap::Space);
        self.optional_expr(decl.value.as_ref(), Gap::Space);
        self.compact_options(decl.options.as_ref());
        self.optional(decl.semicolon, Gap::Inline);
    }

    fn package(&mut self, decl: &Package, gap: Gap) {
        self.token(decl.keyword, gap);
        self.path(decl.path, Gap::Space);
        self.compact_options(decl.options.as_ref());
        self.optional(decl.semicolon, Gap::Inline);
    }

    fn import(&mut self, decl: &Import, gap: Gap) {
        self.token(decl.keyword, gap);
        for modifier in &decl.modifiers {
            self.token(*modifier, Gap::Space);
        }
        self.optional_expr(decl.path.as_ref(), Gap::Space);
        self.compact_options(decl.options.as_ref());
        self.optional(decl.semicolon, Gap::Inline);
    }

    fn range(&mut self, decl: &Range, gap: Gap) {
        self.token(decl.keyword, gap);
        let mut comma = None;
        for item in &decl.ranges {
            self.optional(comma, Gap::Inline);
            self.expr(&item.value, Gap::Space);
            comma = item.delimiter;
        }
        self.compact_options(decl.options.as_ref());
        self.optional(decl.semicolon, Gap::Inline);
    }

    fn def(&mut self, def: &Def, gap: Gap) {
        match def.kind {
            DefKind::Invalid => self.invalid(def, gap),
            DefKind::Field | DefKind::EnumValue => {
                let gap = match &def.ty {
                    Some(ty) => {
                        self.ty(ty, gap);
                        Gap::Space
                    }
                    None => gap,
                };
                self.path(def.name, gap);
                self.value(def);
                self.compact_options(def.options.as_ref());
                self.optional(def.semicolon, Gap::Inline);
            }
            DefKind::Option => {
                self.optional(def.keyword(self.tokens), gap);
                self.path(def.name, Gap::Space);
                if let Some(equals) = def.equals {
                    self.token(equals, Gap::Space);
                    let saved = self.context;
                    self.context.comments.line_to_block = true;
                    self.context.indent_strings = true;
                    self.optional_expr(def.value.as_ref(), Gap::Space);
                    self.context = saved;
                }
                self.optional(def.semicolon, Gap::Inline);
            }
            DefKind::Method => {
                self.optional(def.keyword(self.tokens), gap);
                self.path(def.name, Gap::Space);
                self.signature(def.signature.as_ref());
                self.body_or_semicolon(def);
            }
            _ => {
                let mut gap = gap;
                for prefix in def.ty.iter().flat_map(Type::prefixes) {
                    self.token(prefix, gap);
                    gap = Gap::Space;
                }
                self.optional(def.keyword(self.tokens), gap);
                self.path(def.name, Gap::Space);
                if def.kind == DefKind::Group {
                    self.value(def);
                    self.compact_options(def.options.as_ref());
                }
                if let Some(body) = &def.body {
                    self.body(body);
                }
            }
        }
    }

    fn invalid(&mut self, def: &Def, gap: Gap) {
        if let Some(ty) = &def.ty {
            self.ty(ty, gap);
        }
        self.path(def.name, Gap::Space);
        self.signature(def.signature.as_ref());
        self.value(def);
        self.compact_options(def.options.as_ref());
        self.body_or_semicolon(def);
    }

    fn value(&mut self, def: &Def) {
        if let Some(equals) = def.equals {
            self.token(equals, Gap::Space);
            self.optional_expr(def.value.as_ref(), Gap::Space);
        }
    }

    fn body_or_semicolon(&mut self, def: &Def) {
        match &def.body {
            Some(body) => self.body(body),
            None => self.optional(def.semicolon, Gap::Inline),
        }
    }

    fn signature(&mut self, signature: Option<&Signature>) {
        let Some(signature) = signature else { return };
        if let Some(inputs) = &signature.inputs {
            self.signature_types(inputs, Gap::Preserve);
        }
        if let Some(returns) = signature.returns {
            self.token(returns, Gap::Space);
            if let Some(outputs) = &signature.outputs {
                self.signature_types(outputs, Gap::Space);
            }
        }
    }

    fn signature_types(&mut self, list: &TypeList, gap: Gap) {
        let Some(brackets) = list.brackets else {
            return;
        };
        let (open, close) = self.tokens.ends(brackets);
        let scope = self.trivia.take_scope(Some(open));
        self.token(open, gap);
        let group = self.doc.open_group();
        self.indented(|printer| {
            printer.doc.line(1, When::Broken);
            let mut gap = Gap::Preserve;
            let mut comma = None;
            for (index, item) in list.types.iter().enumerate() {
                printer.hold(scope.slot(index));
                printer.optional(comma, Gap::Inline);
                printer.ty(&item.value, gap);
                comma = item.delimiter;
                gap = Gap::Softline;
            }
            printer.hold_slots(&scope, list.types.len());
            printer.doc.line(1, When::Broken);
        });
        let trailing = self.token_without_trailing(close, Gap::Preserve);
        self.doc.close(group);
        self.trailing(trailing);
    }

    fn body(&mut self, body: &Body) {
        let saved = self.context;
        self.context.comments.line_to_block = false;
        let (open, close) = self.tokens.ends(body.braces);
        let scope = self.trivia.take_scope(Some(open));
        self.token(open, Gap::Space);
        let comments = self.close_comments(close);
        let printable = body
            .decls
            .iter()
            .any(|decl| !matches!(decl, Decl::Empty(_)))
            || !comments.comments.is_empty()
            || scope.has_comments(self.tokens)
            || self.scope_has_comments(open);
        if printable {
            self.indented(|printer| {
                printer.decls(&in_source_order(&body.decls), &scope, false);
                if !comments.comments.is_empty() || printer.pending_has_comments() {
                    printer.comments_before_close(comments.comments, scope.blank_before_close);
                }
            });
            self.close(close, self.tokens.text(close), &comments);
        } else {
            self.token(close, Gap::None);
        }
        self.context = saved;
    }
}
