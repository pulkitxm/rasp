/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Noun;
use super::super::token::{Cursor, Span, TokenId, Tokens};
use super::super::tree::Item;
use super::Parser;
use crate::limit;

#[derive(Clone, Copy)]
pub(super) struct Rules {
    pub(super) within: Noun,
    pub(super) delimiters: &'static [Keyword],
    pub(super) required: bool,
    pub(super) exhaust: bool,
    pub(super) trailing: bool,
}

pub(super) trait List {
    type Element;

    fn rules(&self) -> Rules;
    fn parse(&mut self, parser: &mut Parser<'_>, cursor: &mut Cursor) -> Option<Self::Element>;
    fn describe(tokens: &Tokens<'_>, element: &Self::Element) -> (Span, Noun);
    fn starts(tokens: &Tokens<'_>, token: TokenId) -> bool;
    fn stops(&self, tokens: &Tokens<'_>, token: TokenId) -> bool;
}

impl Parser<'_> {
    pub(super) fn list<L: List>(
        &mut self,
        cursor: &mut Cursor,
        mut list: L,
    ) -> Vec<Item<L::Element>> {
        let rules = list.rules();
        let within = rules.within.within();
        let mut items: Vec<Item<L::Element>> = Vec::new();
        if let Some(token) = self.delimiter(cursor, rules) {
            let text = self.tokens.text(token);
            let span = self.tokens.span(token);
            self.error(Some(span), format!("unexpected leading `{text}` {within}"));
        }
        let mut undelimited = false;
        while let Some(token) = cursor.peek() {
            if limit::step() {
                break;
            }
            let mut skipped = false;
            if !L::starts(&self.tokens, token) {
                if list.stops(&self.tokens, token) {
                    break;
                }
                self.skip_to_element(cursor, &list, token);
                skipped = true;
            }
            let Some(value) = list.parse(self, cursor) else {
                break;
            };
            if !skipped && undelimited {
                let (span, got) = L::describe(&self.tokens, &value);
                self.error(Some(span), format!("unexpected {got} {within}"));
            }
            let delimiter = self.delimiter(cursor, rules);
            while let Some(extra) = self.delimiter(cursor, rules) {
                let text = self.tokens.text(extra);
                let span = self.tokens.span(extra);
                self.error(Some(span), format!("unexpected extra `{text}` {within}"));
            }
            items.push(Item { value, delimiter });
            undelimited = rules.required && delimiter.is_none();
            let stopped = cursor
                .peek()
                .is_some_and(|token| list.stops(&self.tokens, token));
            if undelimited && !rules.exhaust && stopped {
                break;
            }
        }
        self.finish_list(*cursor, rules, items.last().and_then(|item| item.delimiter));
        items
    }

    fn delimiter(&self, cursor: &mut Cursor, rules: Rules) -> Option<TokenId> {
        let next = cursor.peek()?;
        let keyword = self.tokens.keyword(next)?;
        if rules.delimiters.contains(&keyword) {
            cursor.next(&self.tokens)
        } else {
            None
        }
    }

    fn skip_to_element<L: List>(&mut self, cursor: &mut Cursor, list: &L, first: TokenId) {
        let mut end = first;
        cursor.next(&self.tokens);
        while let Some(token) = cursor.peek() {
            if limit::step() {
                break;
            }
            if L::starts(&self.tokens, token) || list.stops(&self.tokens, token) {
                break;
            }
            end = token;
            cursor.next(&self.tokens);
        }
        let place = list.rules().within.within();
        if end == first {
            self.unexpected(first, place);
        } else {
            let span = self.tokens.span(first).join(self.tokens.span(end));
            self.error(Some(span), format!("unexpected tokens {place}"));
        }
    }

    fn finish_list(&mut self, cursor: Cursor, rules: Rules, trailing: Option<TokenId>) {
        let within = rules.within.within();
        if rules.exhaust
            && let (Some(first), Some(last)) = (cursor.peek(), cursor.last(&self.tokens))
        {
            let span = self.tokens.span(first).join(self.tokens.span(last));
            self.error(Some(span), format!("unexpected tokens {within}"));
        } else if let Some(token) = trailing
            && !rules.trailing
        {
            let text = self.tokens.text(token);
            let span = self.tokens.span(token);
            self.error(Some(span), format!("unexpected trailing `{text}` {within}"));
        }
    }
}
