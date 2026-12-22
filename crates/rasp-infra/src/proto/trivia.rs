/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::HashMap;

use super::doc::Gap;
use super::keyword::Keyword;
use super::token::{TokenId, TokenKind, Tokens};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Run {
    start: usize,
    end: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Attached {
    pub(super) leading: Run,
    pub(super) trailing: Run,
}

#[derive(Debug, Default)]
pub(super) struct Scope {
    pub(super) slots: Vec<Run>,
    blank_before: Vec<bool>,
    pub(super) blank_before_close: bool,
}

#[derive(Debug)]
pub(super) struct Trivia {
    attached: Vec<Option<Attached>>,
    scopes: HashMap<Option<TokenId>, Scope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Decl,
    List,
    Dict,
}

struct Walk {
    index: usize,
    end: usize,
    backwards: bool,
}

struct Builder<'t, 'a> {
    tokens: &'t Tokens<'a>,
    trivia: Trivia,
}

struct Tail {
    trailing: Run,
    blank: bool,
}

impl Run {
    pub(super) fn ids(self) -> impl DoubleEndedIterator<Item = TokenId> {
        (self.start..self.end).map(TokenId)
    }

    pub(super) fn is_empty(self) -> bool {
        self.start >= self.end
    }

    fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    fn push(&mut self, token: usize) {
        if self.is_empty() {
            self.start = token;
        }
        self.end = token + 1;
    }

    fn split_at(self, middle: usize) -> (Self, Self) {
        let middle = middle.clamp(self.start, self.end);
        (
            Self {
                start: self.start,
                end: middle,
            },
            Self {
                start: middle,
                end: self.end,
            },
        )
    }

    pub(super) fn has_comment(self, tokens: &Tokens<'_>) -> bool {
        self.ids().any(|id| tokens.kind(id) == TokenKind::Comment)
    }

    pub(super) fn split_after_comment(self, tokens: &Tokens<'_>) -> (Self, Self) {
        let first = self.ids().find(|id| tokens.kind(*id) == TokenKind::Comment);
        self.split_at(first.map_or(self.end, |id| id.0 + 1))
    }

    fn split_line(self, tokens: &Tokens<'_>) -> (Self, Self) {
        let newline = self.ids().find(|id| is_newline(tokens, *id));
        self.split_at(newline.map_or(self.end, |id| id.0))
    }

    fn split_detached(self, tokens: &Tokens<'_>) -> (Self, Self) {
        let mut blank = None;
        for id in self.ids().rev() {
            if tokens.kind(id) != TokenKind::Space {
                blank = None;
            } else if is_newline(tokens, id) {
                if blank.is_some() {
                    break;
                }
                blank = Some(id.0);
            }
        }
        self.split_at(blank.unwrap_or(self.start))
    }
}

pub(super) fn is_newline(tokens: &Tokens<'_>, id: TokenId) -> bool {
    tokens.kind(id) == TokenKind::Space && tokens.text(id) == "\n"
}

impl Scope {
    pub(super) fn blank_before(&self, index: usize) -> bool {
        self.blank_before.get(index).copied().unwrap_or_default()
    }

    pub(super) fn gap_before(&self, index: usize) -> Gap {
        if index > 0 && self.blank_before(index) {
            Gap::Blankline
        } else {
            Gap::Newline
        }
    }

    pub(super) fn slot(&self, index: usize) -> Run {
        self.slots.get(index).copied().unwrap_or_default()
    }

    pub(super) fn has_comments(&self, tokens: &Tokens<'_>) -> bool {
        self.slots.iter().any(|slot| slot.has_comment(tokens))
    }
}

impl Trivia {
    pub(super) fn new(tokens: &Tokens<'_>) -> Self {
        let mut builder = Builder {
            tokens,
            trivia: Self {
                attached: vec![None; tokens.len()],
                scopes: HashMap::new(),
            },
        };
        let walk = Walk {
            index: 0,
            end: tokens.len(),
            backwards: false,
        };
        let scope = builder.scope(walk, None, Mode::Decl);
        builder.trivia.scopes.insert(None, scope);
        builder.trivia
    }

    pub(super) fn token(&self, id: TokenId) -> Option<Attached> {
        self.attached.get(id.0).copied().flatten()
    }

    pub(super) fn take_scope(&mut self, bracket: Option<TokenId>) -> Scope {
        self.scopes.remove(&bracket).unwrap_or_default()
    }

    fn set_leading(&mut self, id: TokenId, leading: Run) {
        if let Some(slot) = self.attached.get_mut(id.0) {
            *slot = Some(Attached {
                leading,
                trailing: Run::default(),
            });
        }
    }

    fn set_trailing(&mut self, id: TokenId, trailing: Run) {
        if let Some(slot) = self.attached.get_mut(id.0) {
            slot.get_or_insert_default().trailing = trailing;
        }
    }
}

impl Walk {
    fn peek(&self) -> Option<TokenId> {
        (self.index < self.end).then_some(TokenId(self.index))
    }

    fn next(&mut self, tokens: &Tokens<'_>) -> Option<TokenId> {
        let id = self.peek()?;
        self.backwards = false;
        let (_, close) = tokens.ends(id);
        self.index = close.0 + 1;
        Some(id)
    }

    fn back(&mut self, tokens: &Tokens<'_>) {
        let (open, _) = tokens.ends(TokenId(self.index));
        let from = if self.backwards { open.0 } else { self.index };
        self.index = from.saturating_sub(1);
        self.backwards = true;
    }

    fn back_by(&mut self, tokens: &Tokens<'_>, count: usize) {
        for _ in 0..count {
            self.back(tokens);
        }
    }

    fn peek_code(&self, tokens: &Tokens<'_>) -> Option<TokenId> {
        let mut walk = Self { ..*self };
        while let Some(id) = walk.next(tokens) {
            if !tokens.kind(id).is_trivia() {
                return Some(id);
            }
        }
        None
    }
}

impl Mode {
    fn separates(self, keyword: Option<Keyword>) -> bool {
        match keyword {
            Some(Keyword::Comma) => self != Self::Decl,
            Some(Keyword::Semicolon) => self == Self::Dict,
            _ => false,
        }
    }
}

impl Builder<'_, '_> {
    fn scope(&mut self, mut walk: Walk, bracket: Option<TokenId>, mode: Mode) -> Scope {
        let tokens = self.tokens;
        let mut pending = Run::default();
        let mut scope = Scope::default();
        let mut blank = false;
        while let Some(id) = walk.next(tokens) {
            if tokens.kind(id).is_trivia() {
                pending.push(id.0);
                continue;
            }
            if scope.slots.is_empty()
                && let Some(open) = bracket
            {
                let (inline, rest) = pending.split_line(tokens);
                if !rest.is_empty() && inline.has_comment(tokens) {
                    self.trivia.set_trailing(open, inline);
                    pending = rest;
                }
            }
            let (detached, attached) = pending.split_detached(tokens);
            blank = blank || (scope.slots.is_empty() && detached.has_comment(tokens));
            scope.slots.push(detached);
            scope.blank_before.push(blank);
            self.trivia.set_leading(id, attached);
            pending = Run::default();
            blank = self.decl(&mut walk, id, mode);
        }
        scope.slots.push(pending);
        if !blank && bracket.is_some() && !pending.is_empty() {
            let (detached, attached) = pending.split_detached(tokens);
            blank = detached.has_comment(tokens) && attached.has_comment(tokens);
        }
        scope.blank_before_close = blank;
        scope
    }

    fn fused(&mut self, id: TokenId, assigned: bool) -> TokenId {
        let tokens = self.tokens;
        let (open, close) = tokens.ends(id);
        let mode = match tokens.keyword(id) {
            Some(Keyword::Brackets) => Mode::List,
            Some(Keyword::Braces | Keyword::Angles) if assigned => Mode::Dict,
            _ => Mode::Decl,
        };
        let walk = Walk {
            index: open.0 + 1,
            end: close.0,
            backwards: false,
        };
        let mut scope = self.scope(walk, Some(open), mode);
        let mut leading = Run::default();
        if let Some(last) = scope.slots.last_mut() {
            (*last, leading) = last.split_detached(tokens);
        }
        self.trivia.scopes.insert(Some(open), scope);
        self.trivia.set_leading(close, leading);
        close
    }

    fn decl(&mut self, walk: &mut Walk, start: TokenId, mode: Mode) -> bool {
        let tokens = self.tokens;
        let mut end = start;
        let mut pending = Run::default();
        let mut assigned = false;
        let mut next = Some(start);
        while let Some(id) = next {
            if id != start && tokens.kind(id).is_trivia() {
                pending.push(id.0);
                next = walk.next(tokens);
                continue;
            }
            if id != start {
                let leading = self.hoist(pending, id, end, mode);
                self.trivia.set_leading(id, leading);
                pending = Run::default();
            }
            let keyword = tokens.keyword(id);
            assigned = assigned || keyword == Some(Keyword::Equals);
            end = if tokens.is_leaf(id) {
                id
            } else {
                self.fused(id, assigned)
            };
            let bounded = match keyword {
                Some(Keyword::Semicolon) => true,
                Some(Keyword::Comma) => mode != Mode::Decl,
                Some(Keyword::Braces) => {
                    let after = walk
                        .peek_code(tokens)
                        .and_then(|after| tokens.keyword(after));
                    !mode.separates(after) && (!assigned || after != Some(Keyword::Semicolon))
                }
                _ => false,
            };
            if bounded {
                break;
            }
            next = walk.next(tokens);
        }
        let Tail { trailing, blank } = self.tail(walk, end, pending);
        if !trailing.is_empty() {
            self.trivia.set_trailing(end, trailing);
        }
        blank
    }

    fn hoist(&mut self, leading: Run, id: TokenId, end: TokenId, mode: Mode) -> Run {
        let tokens = self.tokens;
        let (inline, rest) = leading.split_line(tokens);
        let elided =
            mode == Mode::Dict && tokens.is(id, Keyword::Comma) && tokens.is(end, Keyword::Braces);
        if inline.has_comment(tokens) && (!rest.is_empty() || elided) {
            self.trivia.set_trailing(end, inline);
            rest
        } else {
            leading
        }
    }

    fn tail(&self, walk: &mut Walk, end: TokenId, pending: Run) -> Tail {
        let tokens = self.tokens;
        let mut trailing = Run::default();
        let mut after_newline = false;
        while let Some(id) = walk.next(tokens) {
            let kind = tokens.kind(id);
            let newline = is_newline(tokens, id);
            if !after_newline && !matches!(kind, TokenKind::Space | TokenKind::Comment) {
                walk.back(tokens);
                return Tail {
                    trailing,
                    blank: false,
                };
            }
            if after_newline && kind != TokenKind::Space {
                let (inline, rest) = trailing.split_line(tokens);
                let (detached, attached) = rest.split_detached(tokens);
                walk.back(tokens);
                walk.back_by(tokens, attached.len());
                let (trailing, _) = trailing.split_at(inline.end + detached.len());
                return Tail {
                    trailing,
                    blank: !detached.is_empty(),
                };
            }
            after_newline = after_newline || newline;
            trailing.push(id.0);
        }
        self.tail_of_scope(walk, end, pending, trailing)
    }

    fn tail_of_scope(&self, walk: &mut Walk, end: TokenId, pending: Run, trailing: Run) -> Tail {
        let tokens = self.tokens;
        let mut tail = Tail {
            trailing,
            blank: false,
        };
        let (inline, rest) = trailing.split_line(tokens);
        if !rest.is_empty() {
            walk.back_by(tokens, rest.len());
            tail.trailing = inline;
        } else if !trailing.is_empty() {
            let has_block = trailing
                .ids()
                .any(|id| tokens.is(id, Keyword::BlockComment));
            if tokens.is(end, Keyword::Semicolon) && has_block {
                walk.back_by(tokens, trailing.len());
                tail.trailing = Run::default();
            }
        } else if !pending.is_empty() {
            let (inline, rest) = pending.split_line(tokens);
            if inline.has_comment(tokens) {
                tail.trailing = inline;
            }
            if rest.has_comment(tokens) {
                let (detached, _) = rest.split_detached(tokens);
                tail.blank = !detached.is_empty();
                walk.back_by(tokens, rest.len());
            }
        }
        tail
    }
}
