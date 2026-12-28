/*! The search for the best line breaks, ported from `clang/lib/Format/UnwrappedLineFormatter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHasher};

use super::{BYTES_PER_PENALTY, LineStrategy, UnwrappedLineFormatter};
use crate::budget;
use crate::numbers::saturate;
use crate::state::{LineState, ParenStack, ParenState};
use crate::token::Decision;

const MAX_STATES: usize = 25_000_000;
const MAX_EXACT_STATES: usize = 50_000;
const MOST_KEPT_STATES: usize = 1024;
const NONE: u32 = u32::MAX;

const NEW_LINE: u32 = 1 << 31;

type SharedStack<'a> = Rc<Vec<ParenState<'a>>>;

struct StateNode<'a> {
    state: LineState<'a>,
    shared: Option<SharedStack<'a>>,
    next_with_same_hash: u32,
    is_examined: bool,
}

impl<'a> StateNode<'a> {
    fn share_stack(&mut self) -> SharedStack<'a> {
        let own = &mut self.state.stack.outer;
        Rc::clone(
            self.shared
                .get_or_insert_with(|| Rc::new(std::mem::take(own))),
        )
    }

    fn take_stack(&mut self) -> Option<Vec<ParenState<'a>>> {
        let own = std::mem::take(&mut self.state.stack.outer);
        self.shared.take().map_or(Some(own), Rc::into_inner)
    }
}

fn is_same_stack<'a>(left: &[ParenState<'a>], right: &[ParenState<'a>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .rev()
            .all(|(left, right)| left.is_same(right))
}

#[derive(PartialEq, Eq, Hash)]
struct Position {
    next_token: usize,
    column: u32,
    start_of_line_level: u32,
    lowest_level_on_line: u32,
    start_of_string_literal: u32,
    no_continuation: bool,
}

impl Position {
    fn new(state: &LineState<'_>) -> Self {
        Self {
            next_token: state
                .next_token
                .map_or(0, |tok| std::ptr::from_ref(tok).addr()),
            column: state.column,
            start_of_line_level: state.start_of_line_level,
            lowest_level_on_line: state.lowest_level_on_line,
            start_of_string_literal: state.start_of_string_literal,
            no_continuation: state.no_continuation,
        }
    }

    const fn line_start(&self) -> LineStart {
        (
            self.start_of_line_level,
            self.lowest_level_on_line,
            self.start_of_string_literal,
            self.no_continuation,
        )
    }

    const fn columns(&self, start: u32) -> (usize, u32, u32) {
        (self.next_token, start, self.column / u64::BITS)
    }

    const fn column_bit(&self) -> u64 {
        1 << (self.column % u64::BITS)
    }
}

type LineStart = (u32, u32, u32, bool);

#[derive(Default)]
struct Positions {
    starts: FxHashMap<LineStart, u32>,
    columns: FxHashMap<(usize, u32, u32), u64>,
    reserved: usize,
}

const BYTES_PER_COLUMNS: usize = 2 * size_of::<((usize, u32, u32), u64)>();

impl Positions {
    fn holds(&self, position: &Position) -> bool {
        self.starts
            .get(&position.line_start())
            .and_then(|start| self.columns.get(&position.columns(*start)))
            .is_some_and(|columns| columns & position.column_bit() != 0)
    }

    fn insert(&mut self, position: &Position) -> bool {
        let known = saturate(self.starts.len());
        let start = *self.starts.entry(position.line_start()).or_insert(known);
        let key = position.columns(start);
        let bit = position.column_bit();
        let before = self.columns.len();
        let columns = self.columns.entry(key).or_default();
        let is_new = *columns & bit == 0;
        *columns |= bit;
        if self.columns.len() > before {
            budget::reserve(BYTES_PER_COLUMNS);
            self.reserved += BYTES_PER_COLUMNS;
        }
        is_new
    }
}

impl Drop for Positions {
    fn drop(&mut self) {
        budget::release(self.reserved);
    }
}

#[derive(Default)]
struct Examined {
    exact: FxHashMap<u64, u32>,
    positions: Positions,
    ignores_stack: bool,
}

impl Examined {
    fn insert(&mut self, nodes: &mut [StateNode<'_>], index: u32) -> bool {
        let Some(StateNode { state, .. }) = nodes.get(index as usize) else {
            return false;
        };
        let position = Position::new(state);
        if state.ignore_stack_for_comparison {
            if !self.ignores_stack {
                self.ignores_stack = true;
                for node in nodes.iter().filter(|node| node.is_examined) {
                    self.positions.insert(&Position::new(&node.state));
                }
                self.exact = FxHashMap::default();
            }
            return self.positions.insert(&position);
        }

        let hash = hash_state(&position, &state.stack);
        let head = self.exact.get(&hash).copied().unwrap_or(NONE);
        let mut current = head;
        while let Some(node) = nodes.get(current as usize) {
            if position == Position::new(&node.state) && same_stack(&state.stack, &node.state.stack)
            {
                return false;
            }
            current = node.next_with_same_hash;
        }
        self.exact.insert(hash, index);
        if let Some(node) = nodes.get_mut(index as usize) {
            node.next_with_same_hash = head;
            node.is_examined = true;
        }
        true
    }
}

fn hash_state(position: &Position, stack: &ParenStack<'_>) -> u64 {
    let mut hasher = FxHasher::default();
    position.hash(&mut hasher);
    stack.iter().for_each(|paren| {
        hasher.write_u64(pair(paren.indent.total, paren.last_space));
        hasher.write_u64(pair(paren.nested_block_indent, paren.first_less_less));
        hasher.write_u64(pair(paren.question_column, paren.start_of_function_call));
        let flags = u32::from(paren.break_before_closing_brace)
            | u32::from(paren.break_before_closing_paren) << 1
            | u32::from(paren.avoid_bin_packing) << 2
            | u32::from(paren.break_before_parameter) << 3
            | u32::from(paren.no_line_break) << 4
            | u32::from(paren.last_operator_wrapped) << 5
            | u32::from(paren.contains_line_break) << 6
            | u32::from(paren.contains_unwrapped_builder) << 7
            | u32::from(paren.nested_block_inlined) << 8;
        hasher.write_u64(pair(
            paren.variable_pos,
            flags ^ paren.call_continuation << 9,
        ));
    });
    hasher.finish()
}

fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn same_stack<'a>(left: &ParenStack<'a>, right: &ParenStack<'a>) -> bool {
    left.outer.len() == right.outer.len()
        && left.top.equivalent(&right.top)
        && left
            .outer
            .iter()
            .zip(&right.outer)
            .rev()
            .all(|(left, right)| left.equivalent(right))
}

const KNOWN_STACKS: usize = 1 << 14;

#[derive(Default)]
struct KnownStacks<'a>(Vec<Option<SharedStack<'a>>>);

impl<'a> KnownStacks<'a> {
    fn share(
        &mut self,
        before: SharedStack<'a>,
        stack: Vec<ParenState<'a>>,
    ) -> (SharedStack<'a>, Option<Vec<ParenState<'a>>>) {
        if is_same_stack(&before, &stack) {
            return (before, Some(stack));
        }
        self.0.resize(KNOWN_STACKS, None);
        let mut hasher = FxHasher::default();
        for paren in &stack {
            hasher.write_u64(pair(paren.indent.total, paren.last_space));
            hasher.write_u32(paren.nested_block_indent);
        }
        let at = usize::try_from(hasher.finish() % KNOWN_STACKS as u64).unwrap_or(0);
        let Some(known) = self.0.get_mut(at) else {
            return (Rc::new(stack), None);
        };
        if let Some(known) = known.as_ref().filter(|known| is_same_stack(known, &stack)) {
            return (Rc::clone(known), Some(stack));
        }
        let shared = Rc::new(stack);
        let old = known.replace(Rc::clone(&shared));
        (shared, old.and_then(Rc::into_inner))
    }
}

#[derive(Default)]
pub(super) struct Search<'a> {
    known: KnownStacks<'a>,
    examined: Examined,
    trace: Vec<u32>,
    nodes: Vec<StateNode<'a>>,
    free: Vec<u32>,
    queue: BinaryHeap<Reverse<(u32, u32, u32)>>,
    reserved: usize,
}

impl<'a> Search<'a> {
    fn push(
        &mut self,
        state: LineState<'a>,
        shared: Option<SharedStack<'a>>,
        penalty: u32,
        previous: u32,
        new_line: bool,
    ) {
        let node = StateNode {
            state,
            shared,
            next_with_same_hash: NONE,
            is_examined: false,
        };
        let slot = if let Some(slot) = self.free.pop()
            && let Some(place) = self.nodes.get_mut(slot as usize)
        {
            *place = node;
            slot
        } else {
            let bytes = 2 * size_of::<StateNode<'_>>();
            budget::reserve(bytes);
            self.reserved += bytes;
            let slot = saturate(self.nodes.len());
            self.nodes.push(node);
            slot
        };
        let index = saturate(self.trace.len());
        self.trace
            .push(previous | if new_line { NEW_LINE } else { 0 });
        self.queue.push(Reverse((penalty, index, slot)));
    }

    fn start(&mut self) {
        if self.trace.capacity() > MOST_KEPT_STATES {
            *self = Self::default();
        }
        self.examined.exact.clear();
        self.examined.ignores_stack = false;
        self.trace.clear();
        self.nodes.clear();
        self.free.clear();
        self.queue.clear();
        self.reserved = BYTES_PER_SEARCH;
    }

    fn path(&self, best: u32) -> Vec<bool> {
        let mut path = Vec::with_capacity(64);
        let mut current = best;
        while current != 0
            && let Some(step) = self.trace.get(current as usize)
        {
            path.push(step & NEW_LINE != 0);
            current = step & !NEW_LINE;
        }
        path.reverse();
        path
    }
}

const BYTES_PER_SEARCH: usize = 4 * size_of::<StateNode<'_>>() + 1024;

const fn bytes_of(stack: &Vec<ParenState<'_>>) -> usize {
    stack.capacity() * size_of::<ParenState<'_>>()
}

impl<'a> UnwrappedLineFormatter<'a, '_> {
    pub(super) fn analyze_solution_space(
        &mut self,
        mut initial_state: LineState<'a>,
        dry_run: bool,
    ) -> u32 {
        let mut search = std::mem::take(&mut self.search);
        search.start();
        budget::reserve(BYTES_PER_SEARCH);
        let first = self.copy_state(&initial_state, &initial_state.stack.outer);
        search.push(first, None, 0, 0, false);

        let solution = loop {
            if search.trace.len() > MAX_STATES || budget::is_spent() {
                break None;
            }
            let Some(Reverse((penalty, index, slot))) = search.queue.pop() else {
                break None;
            };
            let count = search.trace.len();
            let Some(node) = search.nodes.get_mut(slot as usize) else {
                break None;
            };
            let Some(next_token) = node.state.next_token else {
                break Some((penalty, index));
            };
            if count > MAX_EXACT_STATES {
                node.state.ignore_stack_for_comparison = true;
            }
            let ignored_stacks = search.examined.ignores_stack;
            if search.examined.insert(&mut search.nodes, slot) {
                let decision = next_token.decision.get();
                if decision != Decision::Break {
                    self.add_next_state(&mut search, penalty, index, slot, false);
                }
                if decision != Decision::Continue {
                    self.add_next_state(&mut search, penalty, index, slot, true);
                }
                if !search.examined.ignores_stack {
                    continue;
                }
            }
            if search.examined.ignores_stack && !ignored_stacks {
                for (at, node) in (0..).zip(&mut search.nodes) {
                    if node.is_examined {
                        node.is_examined = false;
                        self.spare_stacks.extend(node.take_stack());
                        search.free.push(at);
                    }
                }
            }
            if let Some(node) = search.nodes.get_mut(slot as usize) {
                self.spare_stacks.extend(node.take_stack());
                search.free.push(slot);
            }
        };

        budget::release(search.reserved);
        let mut result = 0;
        if let Some((penalty, best)) = solution {
            result = penalty;
            if !dry_run {
                self.apply_solution(&mut initial_state, search.path(best));
            }
        }
        let known = std::mem::take(&mut search.known.0);
        self.spare_stacks
            .extend(known.into_iter().flatten().filter_map(Rc::into_inner));
        self.spare_stacks
            .extend(search.nodes.iter_mut().filter_map(StateNode::take_stack));
        search.nodes.clear();
        search.examined.positions = Positions::default();
        self.search = search;
        let kept = self.spare_stacks.len().min(MAX_EXACT_STATES);
        for stack in self.spare_stacks.drain(kept..) {
            budget::release(bytes_of(&stack));
        }
        result
    }

    pub(super) fn release_memory(&mut self) {
        budget::release(self.penalty_cache.len() * BYTES_PER_PENALTY);
        for stack in self.spare_stacks.drain(..) {
            budget::release(bytes_of(&stack));
        }
    }

    fn copy_state(&mut self, state: &LineState<'a>, stack: &[ParenState<'a>]) -> LineState<'a> {
        let mut outer = self.spare_stacks.pop().unwrap_or_default();
        let known = bytes_of(&outer);
        outer.clear();
        outer.extend_from_slice(stack);
        budget::reserve(bytes_of(&outer) - known);
        let top = state.stack.top.clone();
        LineState {
            stack: ParenStack { outer, top },
            ..*state
        }
    }

    fn add_next_state(
        &mut self,
        search: &mut Search<'a>,
        mut penalty: u32,
        previous: u32,
        slot: u32,
        new_line: bool,
    ) {
        let shares = search.examined.ignores_stack;
        let Some(node) = search.nodes.get_mut(slot as usize) else {
            return;
        };
        let may_follow = |state: &LineState<'a>| {
            if new_line {
                self.indenter.can_break(state)
            } else {
                !self.indenter.must_break(state)
            }
        };
        if !shares && !may_follow(&node.state) {
            return;
        }
        let before = shares.then(|| node.share_stack());
        let stack = before
            .as_ref()
            .map_or(&node.state.stack.outer, |shared| shared);
        let mut state = self.copy_state(&node.state, stack);
        if shares && !may_follow(&state) {
            self.spare_stacks.push(state.stack.outer);
            return;
        }
        let known = bytes_of(&state.stack.outer);
        if !self.format_children(
            LineStrategy::Optimize,
            &mut state,
            new_line,
            true,
            &mut penalty,
        ) {
            budget::reserve(bytes_of(&state.stack.outer) - known);
            self.spare_stacks.push(state.stack.outer);
            return;
        }
        penalty = penalty.wrapping_add(
            self.indenter
                .add_token_to_state(&mut state, new_line, true, 0),
        );
        budget::reserve(bytes_of(&state.stack.outer) - known);
        if shares
            && state.next_token.is_some()
            && search.examined.positions.holds(&Position::new(&state))
        {
            search.trace.push(previous);
            self.spare_stacks.push(state.stack.outer);
            return;
        }
        let shared = before.map(|before| {
            let outer = std::mem::take(&mut state.stack.outer);
            let (shared, spare) = search.known.share(before, outer);
            self.spare_stacks.extend(spare);
            shared
        });
        search.push(state, shared, penalty, previous, new_line);
    }

    fn apply_solution(&mut self, state: &mut LineState<'a>, path: Vec<bool>) {
        for new_line in path {
            let mut penalty = 0;
            self.format_children(LineStrategy::Optimize, state, new_line, false, &mut penalty);
            self.indenter.add_token_to_state(state, new_line, false, 0);
        }
    }
}
