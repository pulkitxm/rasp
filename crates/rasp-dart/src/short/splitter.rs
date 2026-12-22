use super::arena::{Arena, BlockId, ChunkId, NONE, NestingId, RuleId, narrow};
use super::constraints::Constraints;
use super::indent;
use super::queue;
use super::rule::RuleKind;
use super::writer::Layout;
use crate::Result;

const MAX_ATTEMPTS: usize = 5000;
const SAME_INDENTATION_PENALTY: usize = 10_000;

pub(super) const UNBOUND: u32 = 0;

pub(super) const fn bound(value: u32) -> u32 {
    value + 1
}

pub(super) const fn value_of(binding: u32) -> u32 {
    binding.saturating_sub(1)
}

#[derive(Clone, Copy, Debug)]
enum BlockIndent {
    Never,
    Always,
    WhenSplit {
        kind: RuleKind,
        index: u32,
        slot: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub(super) rule: u32,
    pub(super) slot: u32,
    pub(super) hardened: bool,
    space: bool,
    flush_left: bool,
    nesting: u32,
    indent: u32,
    text_length: usize,
    unsplit_length: usize,
    first_span: u32,
    last_span: u32,
    block: Option<BlockId>,
    block_indent: BlockIndent,
}

#[derive(Clone, Copy, Debug)]
struct LocalNesting {
    id: NestingId,
    parent: u32,
    indent: u32,
    marked: bool,
    total: u32,
}

#[derive(Debug, Default)]
pub(super) struct State {
    pub(super) values: Box<[u32]>,
    pub(super) cost: usize,
    pub(super) overflow: usize,
    pub(super) complete: bool,
    pub(super) live: Vec<u32>,
    pub(super) bound_lines: Option<u64>,
    pub(super) constraints: Option<u64>,
    pub(super) disallowed: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
struct Score {
    cost: usize,
    overflow: usize,
}

impl State {
    fn new(values: Box<[u32]>, score: Score) -> Self {
        Self {
            values,
            cost: score.cost,
            overflow: score.overflow,
            complete: true,
            ..Self::default()
        }
    }

    fn weight(&self) -> usize {
        size_of::<Self>() + (self.values.len() + self.live.capacity()) * size_of::<u32>()
    }

    fn is_better_than(&self, other: &Self) -> bool {
        self.complete && (self.overflow, self.cost) < (other.overflow, other.cost)
    }
}

#[derive(Debug, Default)]
pub(super) struct Splitter {
    pub(super) rules: Vec<RuleId>,
    pub(super) lines: Vec<Line>,
    owner: u32,
    page_width: usize,
    rule_costs: Vec<u32>,
    rule_kinds: Vec<RuleKind>,
    nestings: Vec<LocalNesting>,
    spans: Vec<u32>,
    span_costs: Vec<u32>,
    span_marks: Vec<u32>,
    evaluations: u32,
    columns: Vec<Option<u32>>,
    long_lines: Vec<(usize, usize)>,
    pub(super) constraints: Constraints,
    pub(super) states: Vec<State>,
    vacant: Vec<usize>,
    weight: usize,
    held: usize,
    pub(super) queue: Vec<u32>,
    initial: Vec<u32>,
}

pub(super) fn split_line(
    arena: &mut Arena<'_>,
    chunks: &[ChunkId],
    indentation: usize,
    layout: &mut Layout,
) -> Result<()> {
    if chunks.is_empty() {
        return Ok(());
    }
    let mut splitter = arena.idle_splitters.pop().unwrap_or_default();
    splitter.prepare(arena, chunks, narrow(indentation));
    layout.cost += splitter.solve(arena)?;
    layout.columns.extend_from_slice(&splitter.columns);
    splitter.clear();
    arena.idle_splitters.push(splitter);
    Ok(())
}

impl Splitter {
    fn prepare(&mut self, arena: &mut Arena<'_>, chunks: &[ChunkId], indentation: u32) {
        arena.splitters += 1;
        self.owner = arena.splitters;
        self.page_width = arena.page_width;
        self.collect_rules(arena, chunks);
        self.collect_nestings(arena, chunks);
        for &chunk in chunks {
            self.add_line(arena, chunk, indentation);
        }
        self.columns.resize(chunks.len(), None);
    }

    fn clear(&mut self) {
        self.rules.clear();
        self.lines.clear();
        self.rule_costs.clear();
        self.rule_kinds.clear();
        self.nestings.clear();
        self.spans.clear();
        self.span_costs.clear();
        self.span_marks.clear();
        self.evaluations = 0;
        self.columns.clear();
        self.long_lines.clear();
        self.constraints.clear();
        self.states.clear();
        self.vacant.clear();
        self.weight = 0;
        self.held = 0;
        self.queue.clear();
        self.initial.clear();
    }

    fn collect_rules(&mut self, arena: &mut Arena<'_>, chunks: &[ChunkId]) {
        for &chunk in chunks {
            let id = arena.chunk(chunk).rule;
            let rule = arena.rule_mut(id);
            if rule.owner != self.owner {
                rule.owner = self.owner;
                let index = narrow(self.rules.len());
                rule.index = Some(index);
                rule.node = index;
                self.rules.push(id);
                self.rule_costs.push(rule.cost);
                self.rule_kinds.push(rule.kind);
            }
        }
        for &id in &self.rules {
            let mut constraints = std::mem::take(&mut arena.rule_mut(id).constraints);
            constraints.retain(|constraint| arena.rule(constraint.other).index.is_some());
            arena.rule_mut(id).constraints = constraints;
        }
    }

    fn collect_nestings(&mut self, arena: &mut Arena<'_>, chunks: &[ChunkId]) {
        for &chunk in chunks {
            let id = arena.chunk(chunk).nesting;
            let nesting = &mut arena.nestings[id.index()];
            if nesting.owner != self.owner {
                nesting.owner = self.owner;
                self.nestings.push(LocalNesting {
                    id,
                    parent: NONE,
                    indent: nesting.indent,
                    marked: false,
                    total: 0,
                });
            }
        }
        self.nestings.sort_unstable_by_key(|nesting| nesting.id);
        for (i, nesting) in self.nestings.iter_mut().enumerate() {
            arena.nestings[nesting.id.index()].local = narrow(i);
            let mut parent = arena.nestings[nesting.id.index()].parent;
            while let Some(id) = parent {
                let ancestor = arena.nestings[id.index()];
                if ancestor.owner == self.owner {
                    nesting.parent = ancestor.local;
                    break;
                }
                parent = ancestor.parent;
            }
        }
    }

    fn add_line(&mut self, arena: &mut Arena<'_>, id: ChunkId, indentation: u32) {
        let chunk = *arena.chunk(id);
        let rule = arena.rule(chunk.rule);
        let mut line = Line {
            rule: rule.node,
            slot: chunk.slot,
            hardened: rule.hardened,
            space: chunk.space_when_unsplit,
            flush_left: chunk.flush_left,
            nesting: arena.nestings[chunk.nesting.index()].local,
            indent: indentation + chunk.indent,
            text_length: chunk.text_length as usize,
            unsplit_length: 0,
            first_span: narrow(self.spans.len()),
            last_span: 0,
            block: chunk.block,
            block_indent: BlockIndent::Never,
        };
        let mut next = chunk.first_span;
        while let Some(&link) = arena.span_links.get(next as usize) {
            let entry = &mut arena.span_owners[link.span as usize];
            if entry.0 != self.owner {
                *entry = (self.owner, narrow(self.span_costs.len()));
                self.span_costs.push(arena.span_costs[link.span as usize]);
                self.span_marks.push(0);
            }
            self.spans.push(entry.1);
            next = link.next;
        }
        line.last_span = narrow(self.spans.len());
        if let Some(block) = chunk.block {
            let block = &arena.blocks[block.index()];
            line.unsplit_length = block.unsplit_length;
            line.block_indent = match block.argument {
                None => BlockIndent::Never,
                Some(ChunkId::DUMMY) => BlockIndent::Always,
                Some(argument) => {
                    let argument = arena.chunk(argument);
                    let rule = arena.rule(argument.rule);
                    match rule.index {
                        Some(index) if !rule.hardened => BlockIndent::WhenSplit {
                            kind: rule.kind,
                            index,
                            slot: argument.slot,
                        },
                        _ => BlockIndent::Always,
                    }
                }
            };
        }
        self.lines.push(line);
    }

    fn solve(&mut self, arena: &mut Arena<'_>) -> Result<usize> {
        let mut values = std::mem::take(&mut self.initial);
        values.resize(self.rules.len(), UNBOUND);
        let score = self.evaluate(arena, &values)?;
        if self.long_lines.is_empty() {
            self.initial = values;
            return Ok(score.cost);
        }
        self.constraints.compile(arena, &self.rules)?;
        let mut initial = State::new(values.into_boxed_slice(), score);
        self.find_live_rules(&mut initial);
        if initial.live.is_empty() {
            return Ok(initial.cost);
        }
        let mut best = self.store(initial);
        self.queue.push(narrow(best));
        let mut attempts = 0;
        while let Some(state) = queue::remove_first(self) {
            if self.states[state].is_better_than(&self.states[best]) {
                self.forget(best);
                best = state;
                if self.states[best].overflow == 0 {
                    break;
                }
            }
            if attempts > MAX_ATTEMPTS {
                break;
            }
            attempts += 1;
            self.expand(arena, state)?;
            if state != best {
                self.forget(state);
            }
        }
        arena.release(self.held);
        let solution = std::mem::take(&mut self.states[best].values);
        Ok(self.evaluate(arena, &solution)?.cost)
    }

    pub(super) fn store(&mut self, state: State) -> usize {
        self.weight += state.weight();
        if let Some(index) = self.vacant.pop() {
            self.states[index] = state;
            return index;
        }
        self.states.push(state);
        self.states.len() - 1
    }

    pub(super) fn forget(&mut self, index: usize) {
        self.weight -= self.states[index].weight();
        self.states[index] = State::default();
        self.vacant.push(index);
    }

    fn check_limits(&mut self, arena: &mut Arena<'_>) -> Result<()> {
        arena.check_time()?;
        arena.release(self.held);
        self.held = self.weight;
        arena.hold(self.held)
    }

    fn expand(&mut self, arena: &mut Arena<'_>, state: usize) -> Result<()> {
        let live = std::mem::take(&mut self.states[state].live);
        let mut unsplit = self.states[state].values.clone();
        let mut tried = 0;
        for index in 0..self.rules.len() {
            let node = narrow(index);
            if live.binary_search(&node).is_ok() {
                for value in 1..self.constraints.value_count(node) {
                    let mut values = unsplit.clone();
                    let mut must_split = Vec::new();
                    if !self
                        .constraints
                        .try_bind(&mut values, node, value, &mut must_split)
                    {
                        continue;
                    }
                    self.check_limits(arena)?;
                    let score = self.evaluate(arena, &values)?;
                    let mut next = State::new(values, score);
                    self.find_live_rules(&mut next);
                    if !must_split.is_empty() {
                        next.complete = false;
                        next.live.append(&mut must_split);
                        next.live.sort_unstable();
                        next.live.dedup();
                    }
                    next.live.shrink_to_fit();
                    queue::add(self, next);
                }
                tried += 1;
                if tried == live.len() {
                    break;
                }
            }
            if !self.constraints.contains(&self.states[state].values, node)
                && !self
                    .constraints
                    .try_bind(&mut unsplit, node, 0, &mut Vec::new())
            {
                break;
            }
        }
        self.states[state].live = live;
        Ok(())
    }

    fn find_live_rules(&mut self, state: &mut State) {
        let long_lines = std::mem::take(&mut self.long_lines);
        for &(start, end) in &long_lines {
            self.constraints.start_live_rules();
            for line in &self.lines[start..end] {
                self.constraints
                    .add_live_rules(&state.values, line.rule, &mut state.live);
            }
            if !state.live.is_empty() {
                state.live.sort_unstable();
                break;
            }
        }
        self.long_lines = long_lines;
    }

    fn is_split(&self, values: &[u32], line: &Line) -> bool {
        let rule = line.rule as usize;
        line.hardened || self.rule_kinds[rule].is_split(value_of(values[rule]), line.slot)
    }

    pub(super) fn bound_rules_in_unbound_lines(&self, state: usize) -> Vec<(u32, u32)> {
        let values = &self.states[state].values;
        let mut found = Vec::new();
        let mut line_start = 0;
        let mut has_unbound = false;
        for line in &self.lines {
            if self.is_split(values, line) {
                if !has_unbound {
                    found.truncate(line_start);
                }
                line_start = found.len();
                has_unbound = false;
            }
            if self.constraints.contains(values, line.rule) {
                found.push((line.rule, self.constraints.value(values, line.rule)));
            } else {
                has_unbound = true;
            }
        }
        if !has_unbound {
            found.truncate(line_start);
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    fn place_columns(&mut self, values: &[u32]) {
        for i in 0..self.lines.len() {
            let split = self.is_split(values, &self.lines[i]);
            self.columns[i] = split.then_some(0);
            if split {
                self.nestings[self.lines[i].nesting as usize].marked = true;
            }
        }
        for i in 0..self.nestings.len() {
            let nesting = self.nestings[i];
            let parent = self
                .nestings
                .get(nesting.parent as usize)
                .map_or(0, |parent| parent.total);
            let own = if nesting.marked { nesting.indent } else { 0 };
            self.nestings[i].total = parent + own;
            self.nestings[i].marked = false;
        }
        for (line, column) in self.lines.iter().zip(&mut self.columns) {
            let Some(column) = column else {
                continue;
            };
            if line.flush_left {
                continue;
            }
            let block_indented = match line.block_indent {
                BlockIndent::Never => false,
                BlockIndent::Always => true,
                BlockIndent::WhenSplit { kind, index, slot } => {
                    let value = values.get(index as usize).copied().map_or(0, value_of);
                    kind.is_split(value, slot)
                }
            };
            *column = line.indent
                + self.nestings[line.nesting as usize].total
                + if block_indented {
                    indent::EXPRESSION
                } else {
                    0
                };
        }
    }

    fn evaluate(&mut self, arena: &mut Arena<'_>, values: &[u32]) -> Result<Score> {
        self.place_columns(values);
        self.evaluations = self.evaluations.wrapping_add(1);
        self.long_lines.clear();
        let mut cost = 0;
        let mut overflow = 0;
        let mut length = 0;
        let mut start = 0;
        let mut previous: Option<u32> = None;
        for i in 0..self.lines.len() {
            let line = self.lines[i];
            if let Some(column) = self.columns[i] {
                overflow += self.end_line(length, start, i);
                start = i;
                for &span in &self.spans[line.first_span as usize..line.last_span as usize] {
                    let mark = &mut self.span_marks[span as usize];
                    if *mark != self.evaluations {
                        *mark = self.evaluations;
                        cost += self.span_costs[span as usize] as usize;
                    }
                }
                let total = self.nestings[line.nesting as usize].total;
                if let Some(previous) = previous
                    && total != 0
                    && previous != line.nesting
                    && total == self.nestings[previous as usize].total
                {
                    overflow += SAME_INDENTATION_PENALTY;
                }
                previous = Some(line.nesting);
                length = column as usize;
                if let Some(block) = line.block {
                    cost += arena.block_cost(block, column as usize)?;
                }
            } else {
                length += usize::from(line.space) + line.unsplit_length;
            }
            length += line.text_length;
        }
        for (&value, &rule_cost) in values.iter().zip(&self.rule_costs) {
            if value_of(value) != 0 {
                cost += rule_cost as usize;
            }
        }
        overflow += self.end_line(length, start, self.lines.len());
        Ok(Score { cost, overflow })
    }

    fn end_line(&mut self, length: usize, start: usize, end: usize) -> usize {
        let extra = length.saturating_sub(self.page_width);
        if extra > 0 {
            self.long_lines.push((start, end));
        }
        extra
    }
}
