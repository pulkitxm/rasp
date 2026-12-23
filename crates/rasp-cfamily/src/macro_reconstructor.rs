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
        let level = self.level_of(RESULT);
        self.finalize().map_or_else(UnwrappedLine::default, |top| {
            self.create_unwrapped_line(top, level)
        })
    }

    fn level_of(&self, line: usize) -> u32 {
        self.lines.get(line).map_or(0, |line| line.level)
    }

    fn last_node(&self, line: usize) -> Option<&LineNode<'a>> {
        self.lines.get(line)?.tokens.last()
    }

    fn is_filled(&self, line: usize) -> bool {
        self.last_node(line).is_some()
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
        if new_line
            || self
                .last_node(self.current_line())
                .is_some_and(|last| same_tok(parent, last.tok))
        {
            while self.active_lines.len() > 1 {
                match self.last_node(self.current_line()) {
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
            if let Some(last) = self
                .lines
                .get_mut(current)
                .and_then(|line| line.tokens.last_mut())
            {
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
            if role == MacroRole::Hidden {
                let parent = self
                    .active_lines
                    .iter()
                    .rev()
                    .find_map(|line| self.last_node(*line))
                    .map(|last| last.tok);
                if let Some(parent) = parent {
                    self.spelled_parent_to_reconstructed_parent
                        .insert(token_key(token), parent);
                }
            } else {
                self.process_next_reconstructed();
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
                ctx.expanded_from.iter().take(count).copied().collect()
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
            self.prepare_parent(Some(token), true, self.level_of(state.line));
            token.macro_parent.set(true);
            return false;
        } else if let Some(state) = self.macro_call_structure.last().copied() {
            if token.is(Kind::Comma) {
                let last = self.last_node(state.line).and_then(|last| last.tok);
                self.spelled_parent_to_reconstructed_parent
                    .insert(optional_key(last), Some(token));
                token.macro_parent.set(true);
                self.append_token(token, state.line);
                self.prepare_parent(Some(token), true, self.level_of(state.line));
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

    fn finalize(&mut self) -> Option<usize> {
        let root = self.lines.get_mut(RESULT)?.tokens.first_mut()?;
        let mut children = std::mem::take(&mut root.children).into_iter();
        let top = children.next()?;
        let mut last = top;
        for child in children {
            if !self.is_filled(child) {
                continue;
            }
            if let Some(node) = self
                .lines
                .get_mut(last)
                .and_then(|line| line.tokens.last_mut())
            {
                node.children.push(child);
                if let Some(tok) = node.tok {
                    tok.macro_parent.set(true);
                }
            }
            last = child;
        }
        Some(top)
    }

    fn append_token(&mut self, token: Tok<'a>, line: usize) {
        if let Some(line) = self.lines.get_mut(line) {
            line.tokens.push(LineNode {
                tok: Some(token),
                children: Vec::new(),
            });
        }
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
        let nodes = self.lines.get(line).map_or(&[][..], |line| &line.tokens);
        for node in nodes {
            let Some(tok) = node.tok else {
                continue;
            };
            let mut current = UnwrappedLineNode::new(tok);
            let mut children = node
                .children
                .iter()
                .copied()
                .filter(|child| self.is_filled(*child));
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
                    .map(|child| self.level_of(*child))
                    .min()
                    .unwrap_or(0);
                for child in children {
                    let child_level = level
                        .wrapping_add(1)
                        .wrapping_add(self.level_of(child).wrapping_sub(min_child_level));
                    current
                        .children
                        .push(self.create_unwrapped_line(child, child_level));
                }
            }
            tokens.push(current);
        }
    }

    fn last_token_of_parent_line(&self) -> Option<Tok<'a>> {
        let parent = self.active_lines.iter().rev().nth(1);
        let line = parent.or_else(|| self.active_lines.last())?;
        self.last_node(*line)?.tok
    }

    fn current_line(&self) -> usize {
        self.active_lines.last().copied().unwrap_or(RESULT)
    }
}
