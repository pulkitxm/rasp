/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::keyword::Keyword;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenId(pub(super) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    #[must_use]
    pub fn at(offset: usize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    #[must_use]
    pub fn join(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    pub(super) fn cover(spans: impl IntoIterator<Item = Option<Self>>) -> Option<Self> {
        spans.into_iter().flatten().reduce(Self::join)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Space,
    Comment,
    Unrecognized,
    Ident,
    String,
    Number,
    Symbol,
}

impl TokenKind {
    #[must_use]
    pub fn is_trivia(self) -> bool {
        matches!(self, Self::Space | Self::Comment | Self::Unrecognized)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Leaf,
    Open(TokenId),
    Close(TokenId),
}

#[derive(Debug, Clone, Copy)]
struct Token {
    end: usize,
    kind: TokenKind,
    keyword: Option<Keyword>,
    link: Link,
}

#[derive(Debug)]
pub struct Tokens<'a> {
    text: &'a str,
    list: Vec<Token>,
}

impl<'a> Tokens<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            list: Vec::with_capacity(text.len().div_ceil(4)),
        }
    }

    pub(super) fn push(
        &mut self,
        end: usize,
        kind: TokenKind,
        keyword: Option<Keyword>,
    ) -> TokenId {
        self.list.push(Token {
            end,
            kind,
            keyword,
            link: Link::Leaf,
        });
        TokenId(self.list.len().saturating_sub(1))
    }

    pub(super) fn fuse(&mut self, open: TokenId, close: TokenId) {
        if let Some(token) = self.list.get_mut(open.0) {
            token.link = Link::Open(close);
            token.keyword = token.keyword.map(Keyword::fused);
        }
        if let Some(token) = self.list.get_mut(close.0) {
            token.link = Link::Close(open);
            token.keyword = token.keyword.map(Keyword::fused);
        }
    }

    #[must_use]
    pub fn source(&self) -> &'a str {
        self.text
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn ids(&self) -> impl DoubleEndedIterator<Item = TokenId> + use<> {
        (0..self.list.len()).map(TokenId)
    }

    #[must_use]
    pub fn kind(&self, id: TokenId) -> TokenKind {
        self.list
            .get(id.0)
            .map_or(TokenKind::Unrecognized, |token| token.kind)
    }

    #[must_use]
    pub fn keyword(&self, id: TokenId) -> Option<Keyword> {
        self.list.get(id.0).and_then(|token| token.keyword)
    }

    #[must_use]
    pub fn is(&self, id: TokenId, keyword: Keyword) -> bool {
        self.keyword(id) == Some(keyword)
    }

    #[must_use]
    pub fn leaf_span(&self, id: TokenId) -> Span {
        let start =
            id.0.checked_sub(1)
                .and_then(|previous| self.list.get(previous))
                .map_or(0, |token| token.end);
        Span {
            start,
            end: self.list.get(id.0).map_or(start, |token| token.end),
        }
    }

    #[must_use]
    pub fn span(&self, id: TokenId) -> Span {
        let (open, close) = self.ends(id);
        Span {
            start: self.leaf_span(open).start,
            end: self.leaf_span(close).end,
        }
    }

    #[must_use]
    pub fn ends(&self, id: TokenId) -> (TokenId, TokenId) {
        match self.list.get(id.0).map(|token| token.link) {
            Some(Link::Open(close)) => (id, close),
            Some(Link::Close(open)) => (open, id),
            Some(Link::Leaf) | None => (id, id),
        }
    }

    #[must_use]
    pub fn is_leaf(&self, id: TokenId) -> bool {
        let (open, close) = self.ends(id);
        open == close
    }

    #[must_use]
    pub fn text(&self, id: TokenId) -> &'a str {
        self.slice(self.leaf_span(id))
    }

    #[must_use]
    pub fn slice(&self, span: Span) -> &'a str {
        self.text.get(span.start..span.end).unwrap_or_default()
    }

    #[must_use]
    pub fn cursor(&self) -> Cursor {
        Cursor::new(self, 0, self.list.len())
    }

    #[must_use]
    pub fn children(&self, id: TokenId) -> Cursor {
        let (open, close) = self.ends(id);
        Cursor::new(self, open.0.saturating_add(1), close.0)
    }

    #[must_use]
    pub fn starting_at(&self, offset: usize) -> Option<TokenId> {
        let index = self.list.partition_point(|token| token.end <= offset);
        (index < self.list.len()).then_some(TokenId(index))
    }

    #[must_use]
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let before = self.text.get(..offset).unwrap_or(self.text);
        let line = before.bytes().filter(|byte| *byte == b'\n').count();
        let start = before.rfind('\n').map_or(0, |newline| newline + 1);
        (line + 1, before.len().saturating_sub(start) + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    index: usize,
    end: usize,
}

impl Cursor {
    fn new(tokens: &Tokens<'_>, index: usize, end: usize) -> Self {
        let mut cursor = Self { index, end };
        cursor.settle(tokens);
        cursor
    }

    pub(super) fn between(tokens: &Tokens<'_>, start: TokenId, end: TokenId) -> Self {
        Self::new(tokens, start.0, end.0.saturating_add(1))
    }

    fn settle(&mut self, tokens: &Tokens<'_>) {
        while self.index < self.end && tokens.kind(TokenId(self.index)).is_trivia() {
            self.step(tokens);
        }
    }

    fn step(&mut self, tokens: &Tokens<'_>) {
        let (_, close) = tokens.ends(TokenId(self.index));
        self.index = close.0.max(self.index).saturating_add(1);
    }

    #[must_use]
    pub fn peek(&self) -> Option<TokenId> {
        (self.index < self.end).then_some(TokenId(self.index))
    }

    pub fn next(&mut self, tokens: &Tokens<'_>) -> Option<TokenId> {
        let token = self.peek()?;
        self.step(tokens);
        self.settle(tokens);
        Some(token)
    }

    #[must_use]
    pub fn is_done(&self) -> bool {
        self.peek().is_none()
    }

    pub(super) fn last(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        let mut cursor = *self;
        let mut last = None;
        while let Some(token) = cursor.next(tokens) {
            last = Some(token);
        }
        last
    }

    pub(super) fn end(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        (self.end < tokens.len()).then_some(TokenId(self.end))
    }
}
