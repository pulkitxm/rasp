/*! The search for the best line breaks, ported from `clang/lib/Format/UnwrappedLineFormatter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::hash::{Hash, Hasher};

use rustc_hash::{FxHashMap, FxHashSet, FxHasher};

use super::{LineStrategy, UnwrappedLineFormatter};
use crate::budget;
use crate::state::{LineState, ParenState};
use crate::token::Decision;

const MAX_STATES: usize = 25_000_000;
const MAX_EXACT_STATES: usize = 50_000;
const NONE: u32 = u32::MAX;

struct StateNode<'a> {
    state: LineState<'a>,
    previous: u32,
    next_with_same_hash: u32,
    new_line: bool,
    is_examined: bool,
}

impl StateNode<'_> {
    fn size(&self) -> usize {
        size_of::<Self>() + self.state.stack.capacity() * size_of::<ParenState<'_>>()
    }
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
}

#[derive(Default)]
struct Examined {
    exact: FxHashMap<u64, u32>,
    positions: FxHashSet<Position>,
    ignores_stack: bool,
}

impl Examined {
    fn insert(&mut self, nodes: &mut [StateNode<'_>], index: u32) -> bool {
        let state = &nodes[index as usize].state;
        let position = Position::new(state);
        if state.ignore_stack_for_comparison {
            if !self.ignores_stack {
                self.ignores_stack = true;
                self.positions = nodes
                    .iter()
                    .filter(|node| node.is_examined)
                    .map(|node| Position::new(&node.state))
                    .collect();
                self.exact = FxHashMap::default();
            }
            return self.positions.insert(position);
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
        let node = &mut nodes[index as usize];
        node.next_with_same_hash = head;
        node.is_examined = true;
        true
    }
}

fn hash_state(position: &Position, stack: &[ParenState<'_>]) -> u64 {
    let mut hasher = FxHasher::default();
    position.hash(&mut hasher);
    for paren in stack {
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
    }
    hasher.finish()
}

fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

fn same_stack<'a>(left: &[ParenState<'a>], right: &[ParenState<'a>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .rev()
            .all(|(left, right)| left.equivalent(right))
}

struct Search<'a> {
    nodes: Vec<StateNode<'a>>,
    queue: BinaryHeap<Reverse<(u32, u32)>>,
}

impl<'a> UnwrappedLineFormatter<'a, '_> {
    pub(super) fn analyze_solution_space(
        &mut self,
        mut initial_state: LineState<'a>,
        dry_run: bool,
    ) -> u32 {
        let mut search = Search {
            nodes: vec![StateNode {
                state: self.copy_state(&initial_state),
                previous: NONE,
                next_with_same_hash: NONE,
                new_line: false,
                is_examined: false,
            }],
            queue: BinaryHeap::from([Reverse((0, 0))]),
        };
        let mut examined = Examined::default();
        let mut reserved = 0;

        let solution = loop {
            if search.nodes.len() > MAX_STATES || budget::is_spent() {
                break None;
            }
            let Some(Reverse((penalty, index))) = search.queue.pop() else {
                break None;
            };
            let count = search.nodes.len();
            let node = &mut search.nodes[index as usize];
            let Some(next_token) = node.state.next_token else {
                break Some((penalty, index));
            };
            if count > MAX_EXACT_STATES {
                node.state.ignore_stack_for_comparison = true;
            }
            if examined.insert(&mut search.nodes, index) {
                let decision = next_token.decision.get();
                if decision != Decision::Break {
                    self.add_next_state(&mut search, penalty, index, false);
                }
                if decision != Decision::Continue {
                    self.add_next_state(&mut search, penalty, index, true);
                }
                let bytes: usize = search.nodes[count..].iter().map(StateNode::size).sum();
                budget::reserve(bytes);
                reserved += bytes;
                if !examined.ignores_stack {
                    continue;
                }
            }
            let stack = std::mem::take(&mut search.nodes[index as usize].state.stack);
            let bytes = stack.capacity() * size_of::<ParenState<'_>>();
            budget::release(bytes);
            reserved = reserved.saturating_sub(bytes);
            self.spare_stacks.push(stack);
        };

        budget::release(reserved);
        let mut result = 0;
        if let Some((penalty, best)) = solution {
            result = penalty;
            if !dry_run {
                self.apply_solution(&mut initial_state, &search.nodes, best);
            }
        }
        self.spare_stacks
            .extend(search.nodes.into_iter().map(|node| node.state.stack));
        self.spare_stacks.truncate(MAX_EXACT_STATES);
        result
    }

    fn copy_state(&mut self, state: &LineState<'a>) -> LineState<'a> {
        let mut stack = self.spare_stacks.pop().unwrap_or_default();
        stack.clear();
        stack.extend_from_slice(&state.stack);
        LineState { stack, ..*state }
    }

    fn add_next_state(
        &mut self,
        search: &mut Search<'a>,
        mut penalty: u32,
        previous: u32,
        new_line: bool,
    ) {
        let previous_state = &search.nodes[previous as usize].state;
        if new_line && !self.indenter.can_break(previous_state) {
            return;
        }
        if !new_line && self.indenter.must_break(previous_state) {
            return;
        }
        let mut state = self.copy_state(previous_state);
        if !self.format_children(
            LineStrategy::Optimize,
            &mut state,
            new_line,
            true,
            &mut penalty,
        ) {
            self.spare_stacks.push(state.stack);
            return;
        }
        penalty = penalty.wrapping_add(
            self.indenter
                .add_token_to_state(&mut state, new_line, true, 0),
        );
        search
            .queue
            .push(Reverse((penalty, search.nodes.len() as u32)));
        search.nodes.push(StateNode {
            state,
            previous,
            next_with_same_hash: NONE,
            new_line,
            is_examined: false,
        });
    }

    fn apply_solution(&mut self, state: &mut LineState<'a>, nodes: &[StateNode<'a>], best: u32) {
        let mut path = Vec::new();
        let mut current = &nodes[best as usize];
        while let Some(previous) = nodes.get(current.previous as usize) {
            path.push(current.new_line);
            current = previous;
        }
        for new_line in path.into_iter().rev() {
            let mut penalty = 0;
            self.format_children(LineStrategy::Optimize, state, new_line, false, &mut penalty);
            self.indenter.add_token_to_state(state, new_line, false, 0);
        }
    }
}
