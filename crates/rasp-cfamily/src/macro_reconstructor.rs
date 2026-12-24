/*! Reconstruction of macro calls from their expansion, ported from
`clang/lib/Format/MacroCallReconstructor.cpp` and `clang/lib/Format/Macros.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::rc::Rc;

use rustc_hash::FxHashMap;

use crate::budget::{is_spent, is_too_deep_to_lay_out};
use crate::kinds::Kind;
use crate::line::{UnwrappedLine, UnwrappedLineNode};
use crate::token::{MacroRole, OptTok, Tok, same_tok};

pub type Unexpanded<'a> = FxHashMap<usize, Rc<[Tok<'a>]>>;

pub fn token_key(tok: Tok<'_>) -> usize {
    std::ptr::from_ref(tok).addr()
}

fn optional_key(tok: Option<Tok<'_>>) -> usize {
    tok.map_or(0, token_key)
}

struct LineNode<'a> {
    tok: Option<Tok<'a>>,
    children: Vec<usize>,
}

struct ReconstructedLine<'a> {
    level: u32,
    tokens: Vec<LineNode<'a>>,
}

struct Expansion<'a> {
    spelled: Rc<[Tok<'a>]>,
    position: usize,
}

impl<'a> Expansion<'a> {
    fn current(&self) -> Option<Tok<'a>> {
        self.spelled.get(self.position).copied()
    }
}

#[derive(Clone, Copy)]
struct MacroCallState<'a> {
    line: usize,
    parent_last_token: Option<Tok<'a>>,
    macro_call_l_paren: Tok<'a>,
}

pub struct MacroCallReconstructor<'a> {
    lines: Vec<ReconstructedLine<'a>>,
    active_lines: Vec<usize>,
    spelled_parent_to_reconstructed_parent: FxHashMap<usize, Option<Tok<'a>>>,
    active_expansions: Vec<Expansion<'a>>,
    macro_call_structure: Vec<MacroCallState<'a>>,
}

const RESULT: usize = 0;

impl<'a> MacroCallReconstructor<'a> {
    pub fn new(level: u32) -> Self {
        Self {
            lines: vec![ReconstructedLine {
                level,
                tokens: vec![LineNode {
                    tok: None,
                    children: Vec::new(),
                }],
            }],
            active_lines: vec![RESULT],
            spelled_parent_to_reconstructed_parent: FxHashMap::default(),
            active_expansions: Vec::new(),
            macro_call_structure: Vec::new(),
        }
    }

    pub const fn finished(&self) -> bool {
        self.active_expansions.is_empty()
    }

    pub fn add_line(&mut self, line: &UnwrappedLine<'a>, unexpanded: &Unexpanded<'a>) {
        self.add_tokens(line, None, unexpanded);
    }

    fn add_tokens(
        &mut self,
        line: &UnwrappedLine<'a>,
        parent: Option<Tok<'a>>,
        unexpanded: &Unexpanded<'a>,
    ) {
        let mut first = true;
        for node in &line.tokens {
            self.add(node.tok, parent, first, line.level, unexpanded);
            first = false;
            for child in &node.children {
                self.add_tokens(child, Some(node.tok), unexpanded);
            }
        }
    }

    pub fn take_result(mut self) -> UnwrappedLine<'a> {
        self.finalize();
        let level = self.lines[RESULT].level;
        match self.lines[RESULT].tokens[0].children.first() {
            Some(first) => self.create_unwrapped_line(*first, level),
            None => UnwrappedLine::default(),
        }
    }

    fn add(
        &mut self,
        token: Tok<'a>,
        expanded_parent: Option<Tok<'a>>,
        mut first: bool,
        level: u32,
        unexpanded: &Unexpanded<'a>,
    ) {
        let continues_call = !self.active_expansions.is_empty()
            && token.macro_ctx.borrow().as_ref().is_some_and(|ctx| {
                ctx.role != MacroRole::Hidden
                    || self.active_expansions.len() != ctx.expanded_from.len()
            });
        if continues_call && self.reconstruct_active_call_until(token) {
            first = true;
        }
        self.prepare_parent(expanded_parent, first, level);
        if token.macro_ctx.borrow().is_some() {
            self.reconstruct(token, unexpanded);
        } else {
            self.append_token(token, self.current_line());
        }
    }

    fn prepare_parent(&mut self, expanded_parent: Option<Tok<'a>>, new_line: bool, level: u32) {
        let parent = self.parent_in_result(expanded_parent);
        let open_macro_parent = self
            .macro_call_structure
            .last()
            .map(|state| state.macro_call_l_paren)
            .and_then(|l_paren| self.parent_in_result(Some(l_paren)));
        let current = self.current_line();
        if new_line
            || self.lines[current]
                .tokens
                .last()
                .is_some_and(|last| same_tok(parent, last.tok))
        {
            while self.active_lines.len() > 1 {
                match self.lines[self.current_line()].tokens.last() {
                    Some(last)
                        if same_tok(parent, last.tok) || same_tok(last.tok, open_macro_parent) =>
                    {
                        break;
                    }
                    _ => self.active_lines.pop(),
                };
            }
            let child = self.lines.len();
            self.lines.push(ReconstructedLine {
                level,
                tokens: Vec::new(),
            });
            let current = self.current_line();
            if let Some(last) = self.lines[current].tokens.last_mut() {
                last.children.push(child);
            }
            self.active_lines.push(child);
        } else {
            while self.active_lines.len() > 1 {
                let last = self.last_token_of_parent_line();
                if same_tok(parent, last) || last.is_none() || same_tok(last, open_macro_parent) {
                    break;
                }
                self.active_lines.pop();
            }
        }
    }

    fn lookup(&self, parent: Option<Tok<'a>>) -> Option<Tok<'a>> {
        self.spelled_parent_to_reconstructed_parent
            .get(&optional_key(parent))
            .copied()
            .flatten()
    }

    fn parent_in_result(&self, parent: Option<Tok<'a>>) -> Option<Tok<'a>> {
        let Some(mut mapped) = self.lookup(parent) else {
            return parent;
        };
        for _ in 0..self.spelled_parent_to_reconstructed_parent.len() {
            match self.lookup(Some(mapped)) {
                Some(next) => mapped = next,
                None => break,
            }
        }
        mapped.macro_parent.set(true);
        Some(mapped)
    }

    fn reconstruct(&mut self, token: Tok<'a>, unexpanded: &Unexpanded<'a>) {
        let Some((role, starts, ends)) = token.macro_ctx.borrow().as_ref().map(|ctx| {
            (
                ctx.role,
                ctx.start_of_expansion != 0,
                ctx.end_of_expansion != 0,
            )
        }) else {
            return;
        };
        if starts {
            self.start_reconstruction(token, unexpanded);
            if role != MacroRole::Hidden {
                self.reconstruct_active_call_until(token);
            }
        }
        if self
            .active_expansions
            .last()
            .is_some_and(|expansion| expansion.current().is_some())
        {
            if role != MacroRole::Hidden {
                self.process_next_reconstructed();
            } else {
                let parent = self
                    .active_lines
                    .iter()
                    .rev()
                    .find_map(|line| self.lines[*line].tokens.last())
                    .map(|last| last.tok);
                if let Some(parent) = parent {
                    self.spelled_parent_to_reconstructed_parent
                        .insert(token_key(token), parent);
                }
            }
        }
        if ends {
            self.end_reconstruction(token);
        }
    }

    fn start_reconstruction(&mut self, token: Tok<'a>, unexpanded: &Unexpanded<'a>) {
        let started = token
            .macro_ctx
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |ctx| {
                let count = ctx
                    .expanded_from
                    .len()
                    .saturating_sub(self.active_expansions.len());
                ctx.expanded_from[..count].to_vec()
            });
        for id in started.iter().rev() {
            let Some(spelled) = unexpanded.get(&token_key(id)) else {
                continue;
            };
            self.active_expansions.push(Expansion {
                spelled: Rc::clone(spelled),
                position: 0,
            });
            self.process_next_reconstructed();
            let next = self.active_expansions.last().and_then(Expansion::current);
            if next.is(Kind::LParen) {
                self.process_next_reconstructed();
            }
        }
    }

    fn reconstruct_active_call_until(&mut self, token: Tok<'a>) -> bool {
        let mut passed_macro_comma = false;
        while self
            .active_expansions
            .last()
            .and_then(Expansion::current)
            .is_some_and(|spelled| !spelled.same(token))
        {
            passed_macro_comma = self.process_next_reconstructed() || passed_macro_comma;
        }
        passed_macro_comma
    }

    fn end_reconstruction(&mut self, token: Tok<'a>) {
        let ends = token
            .macro_ctx
            .borrow()
            .as_ref()
            .map_or(0, |ctx| ctx.end_of_expansion);
        for _ in 0..ends {
            while self
                .active_expansions
                .last()
                .is_some_and(|expansion| expansion.current().is_some())
            {
                self.process_next_reconstructed();
            }
            self.active_expansions.pop();
        }
    }

    fn process_next_reconstructed(&mut self) -> bool {
        let depth = self.active_expansions.len();
        let Some(expansion) = self.active_expansions.last_mut() else {
            return false;
        };
        let Some(token) = expansion.current() else {
            return false;
        };
        expansion.position += 1;
        let context = token
            .macro_ctx
            .borrow()
            .as_ref()
            .map(|ctx| (ctx.role, ctx.expanded_from.len()));
        if let Some((role, expanded_from)) = context {
            if role == MacroRole::Hidden || depth < expanded_from {
                return false;
            }
        } else if token.is(Kind::LParen) {
            let state = MacroCallState {
                line: self.current_line(),
                parent_last_token: self.last_token_of_parent_line(),
                macro_call_l_paren: token,
            };
            self.macro_call_structure.push(state);
            self.spelled_parent_to_reconstructed_parent
                .insert(optional_key(state.parent_last_token), Some(token));
            self.append_token(token, self.current_line());
            self.prepare_parent(Some(token), true, self.lines[state.line].level);
            token.macro_parent.set(true);
            return false;
        } else if let Some(state) = self.macro_call_structure.last().copied() {
            if token.is(Kind::Comma) {
                let last = self.lines[state.line]
                    .tokens
                    .last()
                    .and_then(|last| last.tok);
                self.spelled_parent_to_reconstructed_parent
                    .insert(optional_key(last), Some(token));
                token.macro_parent.set(true);
                self.append_token(token, state.line);
                self.prepare_parent(Some(token), true, self.lines[state.line].level);
                return true;
            }
            if token.is(Kind::RParen) {
                self.append_token(token, state.line);
                self.spelled_parent_to_reconstructed_parent
                    .remove(&optional_key(state.parent_last_token));
                self.macro_call_structure.pop();
                return false;
            }
        }
        self.append_token(token, self.current_line());
        false
    }

    fn finalize(&mut self) {
        let children = std::mem::take(&mut self.lines[RESULT].tokens[0].children);
        let mut children = children.into_iter();
        let Some(top) = children.next() else {
            return;
        };
        let mut last = top;
        for child in children {
            if self.lines[child].tokens.is_empty() {
                continue;
            }
            if let Some(node) = self.lines[last].tokens.last_mut() {
                node.children.push(child);
                if let Some(tok) = node.tok {
                    tok.macro_parent.set(true);
                }
            }
            last = child;
        }
        self.lines[RESULT].tokens[0].children.push(top);
    }

    fn append_token(&mut self, token: Tok<'a>, line: usize) {
        self.lines[line].tokens.push(LineNode {
            tok: Some(token),
            children: Vec::new(),
        });
    }

    fn create_unwrapped_line(&self, line: usize, level: u32) -> UnwrappedLine<'a> {
        let mut result = UnwrappedLine {
            level,
            ..UnwrappedLine::default()
        };
        self.add_nodes(line, level, &mut result.tokens);
        result
    }

    fn add_nodes(&self, line: usize, level: u32, tokens: &mut Vec<UnwrappedLineNode<'a>>) {
        if is_too_deep_to_lay_out() || is_spent() {
            return;
        }
        for node in &self.lines[line].tokens {
            let Some(tok) = node.tok else {
                continue;
            };
            let mut current = UnwrappedLineNode::new(tok);
            let mut children = node
                .children
                .iter()
                .copied()
                .filter(|child| !self.lines[*child].tokens.is_empty());
            let count = children.clone().count();
            if count == 1 && tok.is_one_of((Kind::LParen, Kind::Comma)) {
                tokens.push(current);
                if let Some(child) = children.next() {
                    self.add_nodes(child, level, tokens);
                }
                continue;
            }
            if count > 0 {
                let min_child_level = node
                    .children
                    .iter()
                    .map(|child| self.lines[*child].level)
                    .min()
                    .unwrap_or(0);
                for child in children {
                    let child_level = level
                        .wrapping_add(1)
                        .wrapping_add(self.lines[child].level.wrapping_sub(min_child_level));
                    current
                        .children
                        .push(self.create_unwrapped_line(child, child_level));
                }
            }
            tokens.push(current);
        }
    }

    fn last_token_of_parent_line(&self) -> Option<Tok<'a>> {
        let line = self.active_lines[self.active_lines.len().saturating_sub(2)];
        self.lines[line].tokens.last().and_then(|last| last.tok)
    }

    fn current_line(&self) -> usize {
        self.active_lines.last().copied().unwrap_or(RESULT)
    }
}
