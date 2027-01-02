use std::cmp::Ordering;
use std::time::Duration;

use rasp_write::watched_time;

use super::layout::Layout;
use super::output::{Measure, Output};
use super::piece::{PieceId, Pieces};
use super::state::{State, UNSPLIT};
use super::style::Style;

use crate::Error;

const MAX_ATTEMPTS: usize = 10000;

pub(super) type Binding = (PieceId, State);

#[derive(Clone, Copy, Debug)]
pub(super) struct Root {
    pub piece: PieceId,
    pub state: Option<State>,
    pub indent: u32,
    pub subsequent_indent: u32,
}

#[derive(Debug)]
pub(super) struct Solution {
    pub cost: u32,
    pub subtree_cost: u32,
    pub overflow: u32,
    pub is_valid: bool,
    pub is_dead_end: bool,
    pub bindings: Vec<Binding>,
    pub expandable: Vec<PieceId>,
}

impl Solution {
    pub fn new(cost: u32, bindings: Vec<Binding>) -> Self {
        Self {
            cost,
            subtree_cost: 0,
            overflow: 0,
            is_valid: true,
            is_dead_end: false,
            bindings,
            expandable: Vec::new(),
        }
    }

    fn weight(&self) -> usize {
        size_of::<Self>()
            + self.bindings.capacity() * size_of::<Binding>()
            + self.expandable.capacity() * size_of::<PieceId>()
    }

    fn total_cost(&self) -> u32 {
        self.cost + self.subtree_cost
    }

    fn state(&self, piece: PieceId) -> State {
        self.bindings
            .iter()
            .find(|(bound, _)| *bound == piece)
            .map_or(UNSPLIT, |(_, state)| *state)
    }

    fn compare(&self, other: &Self) -> Ordering {
        self.total_cost()
            .cmp(&other.total_cost())
            .then(self.overflow.cmp(&other.overflow))
            .then_with(|| self.compare_bindings(other))
    }

    fn compare_bindings(&self, other: &Self) -> Ordering {
        for (index, binding) in self.bindings.iter().enumerate() {
            if other.bindings.get(index) == Some(binding) {
                continue;
            }
            let (piece, state) = *binding;
            let other_state = other.state(piece);
            if state != other_state {
                return state.value.cmp(&other_state.value);
            }
        }
        Ordering::Equal
    }
}

#[derive(Default)]
struct Queue {
    heap: Vec<Solution>,
}

impl Queue {
    fn push(&mut self, solution: Solution) {
        self.heap.push(solution);
        let mut index = self.heap.len() - 1;
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.heap[index].compare(&self.heap[parent]) == Ordering::Greater {
                break;
            }
            self.heap.swap(index, parent);
            index = parent;
        }
    }

    fn pop(&mut self) -> Option<Solution> {
        if self.heap.is_empty() {
            return None;
        }
        let first = self.heap.swap_remove(0);
        self.sink_first();
        Some(first)
    }

    fn sink_first(&mut self) {
        let heap = &mut self.heap;
        let mut index = 0;
        loop {
            let left = index * 2 + 1;
            let right = left + 1;
            if right >= heap.len() {
                if left < heap.len() && heap[index].compare(&heap[left]) == Ordering::Greater {
                    heap.swap(index, left);
                }
                return;
            }
            let least = if heap[left].compare(&heap[right]) == Ordering::Less {
                left
            } else {
                right
            };
            if heap[index].compare(&heap[least]) != Ordering::Greater {
                return;
            }
            heap.swap(index, least);
            index = least;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    stamp: u32,
    state: Option<State>,
}

#[derive(Clone, Copy)]
pub(super) struct Solved {
    pub cost: u32,
    pub overflow: u32,
    entry: usize,
}

struct CacheEntry {
    indent: u32,
    subsequent_indent: u32,
    cost: u32,
    overflow: u32,
    bindings: Box<[Binding]>,
    next: Option<usize>,
}

pub(super) struct Solver<'a> {
    pub pieces: &'a Pieces,
    pub style: Style,
    slots: Vec<Slot>,
    stamp: u32,
    cache: Vec<Option<usize>>,
    entries: Vec<CacheEntry>,
    deadline: Option<Duration>,
    most_held: usize,
    held: usize,
    kept: usize,
    pub stopped: Option<Error>,
}

impl<'a> Solver<'a> {
    pub fn new(
        pieces: &'a Pieces,
        style: Style,
        deadline: Option<Duration>,
        most_held: usize,
    ) -> Self {
        Self {
            pieces,
            style,
            slots: vec![Slot::default(); pieces.len()],
            stamp: 0,
            cache: vec![None; pieces.len()],
            entries: Vec::new(),
            deadline,
            most_held,
            held: 0,
            kept: 0,
            stopped: None,
        }
    }

    pub fn activate(&mut self, solution: &Solution) -> u32 {
        self.stamp += 1;
        let stamp = self.stamp;
        for &(piece, state) in &solution.bindings {
            self.slot(stamp, piece).state = Some(state);
        }
        stamp
    }

    fn slot(&mut self, stamp: u32, piece: PieceId) -> &mut Slot {
        let slot = &mut self.slots[piece.index()];
        if slot.stamp != stamp {
            *slot = Slot { stamp, state: None };
        }
        slot
    }

    pub fn bound_state(&self, stamp: u32, piece: PieceId) -> Option<State> {
        self.pieces.pinned(piece).or_else(|| {
            let slot = &self.slots[piece.index()];
            if slot.stamp == stamp {
                slot.state
            } else {
                None
            }
        })
    }

    pub fn set_state(&mut self, stamp: u32, piece: PieceId, state: State) {
        self.slot(stamp, piece).state = Some(state);
    }

    fn cached(&self, root: Root) -> Option<usize> {
        let mut next = self.cache[root.piece.index()];
        while let Some(index) = next {
            let entry = &self.entries[index];
            if entry.indent == root.indent && entry.subsequent_indent == root.subsequent_indent {
                return Some(index);
            }
            next = entry.next;
        }
        None
    }

    pub fn find(&mut self, root: Root) -> Solved {
        let index = match self.cached(root) {
            Some(index) => index,
            None => {
                let held = self.held;
                let solution = self.solve(root);
                self.held = held;
                self.kept +=
                    size_of::<CacheEntry>() + solution.bindings.len() * size_of::<Binding>();
                self.entries.push(CacheEntry {
                    indent: root.indent,
                    subsequent_indent: root.subsequent_indent,
                    cost: solution.total_cost(),
                    overflow: solution.overflow,
                    bindings: solution.bindings.into_boxed_slice(),
                    next: self.cache[root.piece.index()],
                });
                let index = self.entries.len() - 1;
                self.cache[root.piece.index()] = Some(index);
                index
            }
        };
        let entry = &self.entries[index];
        Solved {
            cost: entry.cost,
            overflow: entry.overflow,
            entry: index,
        }
    }

    fn solve(&mut self, root: Root) -> Solution {
        let width = u32::try_from(self.style.page_width).unwrap_or(u32::MAX);
        if root.state.is_none()
            && self
                .pieces
                .fits(root.piece, width.saturating_sub(root.indent))
        {
            debug_assert!(
                self.stays_unsplit(root),
                "a piece that fits on one line would split"
            );
            return Solution::new(0, Vec::new());
        }
        self.search(root)
    }

    fn stays_unsplit(&mut self, root: Root) -> bool {
        let found = self.search(root);
        self.stopped.is_some()
            || found.is_valid
                && found.overflow == 0
                && found.total_cost() == 0
                && found.bindings.iter().all(|&(_, state)| state == UNSPLIT)
    }

    fn search(&mut self, root: Root) -> Solution {
        let mut measure = Measure;
        let empty = Solution::new(0, Vec::new());
        let mut first = Layout::new(self, root, empty, &mut measure);
        if let Some(state) = root.state {
            first.bind(root.piece, state);
        }
        let first = first.run();
        self.hold(first.weight());
        let mut queue = Queue::default();
        let mut best: Option<Solution> = None;
        let mut next = Some(first);
        let mut attempts = 0;
        while let Some(solution) = next {
            attempts += 1;
            if solution.is_valid && solution.overflow == 0 {
                return solution;
            }
            if self.must_stop() {
                return solution;
            }
            self.held -= solution.weight();
            self.expand(root, &solution, &mut queue);
            let is_better = best.as_ref().is_none_or(|best| {
                solution.is_valid && (!best.is_valid || solution.overflow < best.overflow)
            });
            if is_better {
                best = Some(solution);
            }
            next = if attempts < MAX_ATTEMPTS {
                queue.pop()
            } else {
                None
            };
        }
        best.unwrap_or_else(|| Solution::new(0, Vec::new()))
    }

    fn must_stop(&mut self) -> bool {
        if self.stopped.is_none() && self.deadline.is_some_and(|end| watched_time() >= end) {
            self.stopped = Some(Error::TimedOut);
        }
        self.stopped.is_some()
    }

    fn hold(&mut self, bytes: usize) {
        self.held += bytes;
        if self.held + self.kept > self.most_held && self.stopped.is_none() {
            self.stopped = Some(Error::TooLarge);
        }
    }

    fn expand(&mut self, root: Root, parent: &Solution, queue: &mut Queue) {
        for (index, &piece) in parent.expandable.iter().enumerate() {
            for &state in self.pieces.meta(piece).states {
                if self.must_stop() {
                    return;
                }
                let mut bindings = Vec::with_capacity(parent.bindings.len() + index + 8);
                bindings.extend_from_slice(&parent.bindings);
                let solution = Solution::new(parent.cost, bindings);
                let mut measure = Measure;
                let mut layout = Layout::new(self, root, solution, &mut measure);
                for &earlier in &parent.expandable[..index] {
                    layout.bind(earlier, UNSPLIT);
                }
                layout.bind(piece, state);
                if layout.solution.is_dead_end {
                    continue;
                }
                let solution = layout.run();
                if !solution.is_dead_end {
                    self.hold(solution.weight());
                    queue.push(solution);
                }
            }
        }
    }

    pub fn write(&mut self, root: Root, output: &mut Output<'_>) {
        let solved = self.find(root);
        self.write_solved(root, solved, output);
    }

    pub fn write_solved(&mut self, root: Root, solved: Solved, output: &mut Output<'_>) {
        let bindings = self.entries[solved.entry].bindings.to_vec();
        output.begin_group(root.indent);
        Layout::new(self, root, Solution::new(0, bindings), output).run();
        output.end_group();
    }
}
