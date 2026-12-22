/*! The token stream read by the parser, ported from `clang/lib/Format/FormatTokenSource.h` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use rustc_hash::FxHashMap;

use crate::budget::is_spent;
use crate::kinds::Kind;
use crate::token::{Arenas, Tok, continues_line_comment};

struct MacroState<'a> {
    fake_eof: Tok<'a>,
    token: Option<Tok<'a>>,
    previous_token: Option<Tok<'a>>,
}

impl MacroState<'_> {
    fn eof(&self) -> bool {
        self.token.is_some_and(|token| {
            token.has_unescaped_newline.get()
                && !continues_line_comment(token, self.previous_token, self.previous_token)
        })
    }
}

pub struct TokenSource<'a> {
    arenas: &'a Arenas<'a>,
    tokens: Vec<Tok<'a>>,
    last: Tok<'a>,
    position: Option<usize>,
    jumps: FxHashMap<usize, usize>,
    macro_state: Option<MacroState<'a>>,
}

impl<'a> TokenSource<'a> {
    pub fn new(arenas: &'a Arenas<'a>, mut tokens: Vec<Tok<'a>>) -> Self {
        let last = match tokens.last() {
            Some(last) => *last,
            None => {
                let eof = new_eof(arenas);
                tokens.push(eof);
                eof
            }
        };
        Self {
            arenas,
            tokens,
            last,
            position: None,
            jumps: FxHashMap::default(),
            macro_state: None,
        }
    }

    pub fn reset(&mut self) {
        self.position = None;
        self.macro_state = None;
    }

    fn at(&self, position: usize) -> Tok<'a> {
        self.tokens.get(position).copied().unwrap_or(self.last)
    }

    fn successor(&self, current: Option<usize>) -> usize {
        let next = current.map_or(0, |position| position + 1);
        if self.jumps.is_empty() {
            return next;
        }
        self.jumps.get(&next).copied().unwrap_or(next)
    }

    fn indexed_next(&mut self) -> Tok<'a> {
        if is_spent() {
            self.position = Some(self.tokens.len());
            return self.last;
        }
        if let Some(position) = self.position {
            let token = self.at(position);
            if token.is(Kind::Eof) {
                return token;
            }
        }
        let next = self.successor(self.position);
        self.position = Some(next);
        self.at(next)
    }

    fn indexed_peek(&self, skip_comment: bool) -> Tok<'a> {
        if let Some(position) = self.position {
            let token = self.at(position);
            if token.is(Kind::Eof) {
                return token;
            }
        }
        let mut next = self.successor(self.position);
        if skip_comment {
            while next < self.tokens.len() && self.at(next).is(Kind::Comment) {
                next = self.successor(Some(next));
            }
        }
        self.at(next)
    }

    pub fn next_token(&mut self) -> Tok<'a> {
        if self.macro_state.is_none() {
            return self.indexed_next();
        }
        let next = self.indexed_next();
        let Some(state) = &mut self.macro_state else {
            return next;
        };
        state.previous_token = state.token;
        state.token = Some(next);
        if state.eof() { state.fake_eof } else { next }
    }

    pub fn next_non_comment(&mut self) -> Tok<'a> {
        loop {
            let token = self.next_token();
            if token.is_not(Kind::Comment) {
                return token;
            }
        }
    }

    pub fn previous_token(&self) -> Option<Tok<'a>> {
        self.position
            .and_then(|position| position.checked_sub(1))
            .map(|position| self.at(position))
    }

    fn peek(&self, skip_comment: bool) -> Tok<'a> {
        if let Some(state) = &self.macro_state
            && state.eof()
        {
            return state.fake_eof;
        }
        self.indexed_peek(skip_comment)
    }

    pub fn peek_next_token(&self) -> Tok<'a> {
        self.peek(false)
    }

    pub fn peek_next_non_comment(&self) -> Tok<'a> {
        self.peek(true)
    }

    pub fn position(&self) -> usize {
        self.position.unwrap_or(0)
    }

    pub fn set_position(&mut self, position: usize) -> Tok<'a> {
        self.position = Some(position);
        let token = self.at(position);
        if let Some(state) = &mut self.macro_state {
            state.previous_token = None;
            state.token = Some(token);
        }
        token
    }

    pub fn insert_tokens(&mut self, new: &[Tok<'a>]) -> Tok<'a> {
        let next = self.tokens.len();
        let position = self.position();
        self.tokens.extend_from_slice(new);
        self.jumps.insert(self.tokens.len() - 1, position);
        self.position = Some(next);
        self.at(next)
    }

    pub fn enter_macro(&mut self) {
        self.macro_state = Some(MacroState {
            fake_eof: new_eof(self.arenas),
            token: None,
            previous_token: None,
        });
    }

    pub fn leave_macro(&mut self) -> Option<Tok<'a>> {
        self.macro_state.take().and_then(|state| state.token)
    }
}

fn new_eof<'a>(arenas: &'a Arenas<'a>) -> Tok<'a> {
    let eof = arenas.new_token();
    eof.kind.set(Kind::Eof);
    eof
}
