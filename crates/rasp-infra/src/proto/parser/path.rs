/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::token::{Cursor, TokenId, TokenKind};
use super::super::tree::Path;
use super::{Parser, starts_path};

impl Parser<'_> {
    fn is_separator(&self, token: TokenId) -> bool {
        matches!(
            self.tokens.keyword(token),
            Some(Keyword::Dot | Keyword::Slash)
        )
    }

    pub(super) fn path(&mut self, cursor: &mut Cursor) -> Option<Path> {
        let start = cursor.peek()?;
        if !starts_path(&self.tokens, start) {
            let got = Noun::of_token(&self.tokens, start);
            let span = self.tokens.span(start);
            self.error(Some(span), format!("unexpected {got}"));
            return None;
        }
        let mut separator = None;
        if self.is_separator(start) {
            separator = cursor.next(&self.tokens);
        }
        let mut end = start;
        while let Some(next) = cursor.peek() {
            let named = next == start || separator.is_some();
            if self.is_separator(next) {
                let first = cursor.next(&self.tokens);
                separator = if separator.is_some() {
                    Some(self.extra_separators(cursor, next))
                } else {
                    first
                };
            } else if self.tokens.kind(next) == TokenKind::Ident && named {
                end = next;
                separator = None;
                cursor.next(&self.tokens);
            } else if self.tokens.is(next, Keyword::Parens) && named {
                self.extension(next, start);
                end = next;
                separator = None;
                cursor.next(&self.tokens);
            } else {
                if let Some(separator) = separator {
                    self.unexpected(next, Noun::QualifiedName.after());
                    end = separator;
                }
                break;
            }
        }
        Some(Path { start, end })
    }

    fn extra_separators(&mut self, cursor: &mut Cursor, first: TokenId) -> TokenId {
        let mut last = first;
        while let Some(token) = cursor.peek().filter(|token| self.is_separator(*token)) {
            last = token;
            cursor.next(&self.tokens);
        }
        let place = Noun::of_token(&self.tokens, first).after();
        let span = self.tokens.span(first).join(self.tokens.span(last));
        self.error(Some(span), format!("unexpected tokens {place}"));
        last
    }

    fn extension(&mut self, parens: TokenId, start: TokenId) {
        let mut contents = self.tokens.children(parens);
        if self.enter(parens) {
            self.path(&mut contents);
        }
        self.leave();
        if contents.peek().is_some() {
            self.unexpected(start, Noun::ExtensionName.after());
        }
    }
}
