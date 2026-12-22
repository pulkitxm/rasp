use super::arena::{Arena, Block, BlockId, Chunk, ChunkId, NestingId, RuleId, narrow};
use super::comment::{Comment, CommentType};
use super::rule::Rule;
use super::{cost, indent};
use crate::Result;

#[derive(Debug)]
struct Level {
    chunks: Vec<ChunkId>,
    pending_newlines: u8,
    pending_space: bool,
    pending_nested: bool,
    pending_flush_left: bool,
    after_comment: bool,
    rules: Vec<RuleId>,
    hard_split_rules: Vec<RuleId>,
    lazy_rules: Vec<RuleId>,
    open_spans: Vec<(usize, u32)>,
    indents: Vec<u32>,
    nesting: NestingId,
    pending_nesting: Option<NestingId>,
    block_argument_nesting: Vec<NestingId>,
    prevent_split: u32,
}

impl Level {
    fn new() -> Self {
        Self {
            chunks: Vec::new(),
            pending_newlines: 0,
            pending_space: false,
            pending_nested: false,
            pending_flush_left: false,
            after_comment: false,
            rules: Vec::new(),
            hard_split_rules: Vec::new(),
            lazy_rules: Vec::new(),
            open_spans: Vec::new(),
            indents: vec![0],
            nesting: NestingId::ROOT,
            pending_nesting: None,
            block_argument_nesting: vec![NestingId::ROOT],
            prevent_split: 0,
        }
    }

    fn reset(&mut self) {
        self.chunks = Vec::new();
        self.pending_newlines = 0;
        self.pending_space = false;
        self.pending_nested = false;
        self.pending_flush_left = false;
        self.after_comment = false;
        self.rules.clear();
        self.hard_split_rules.clear();
        self.lazy_rules.clear();
        self.open_spans.clear();
        self.indents.clear();
        self.indents.push(0);
        self.nesting = NestingId::ROOT;
        self.pending_nesting = None;
        self.block_argument_nesting.clear();
        self.block_argument_nesting.push(NestingId::ROOT);
        self.prevent_split = 0;
    }

    fn indentation(&self) -> u32 {
        self.indents.last().copied().unwrap_or(0)
    }

    fn current_nesting(&self) -> NestingId {
        self.pending_nesting.unwrap_or(self.nesting)
    }

    fn commit_nesting(&mut self) {
        if let Some(nesting) = self.pending_nesting.take() {
            self.nesting = nesting;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Split {
    hard: bool,
    double: bool,
    nest: bool,
    space: bool,
    merge_empty: bool,
}

#[derive(Debug)]
pub(super) struct ChunkBuilder<'a> {
    pub(super) arena: Arena<'a>,
    level: Level,
    parents: Vec<Level>,
    idle_levels: Vec<Level>,
}

impl<'a> ChunkBuilder<'a> {
    pub(super) fn new(page_width: usize, indentation: usize, tokens: usize) -> Self {
        let mut level = Level::new();
        level.indents.push(narrow(indentation));
        Self {
            arena: Arena::new(page_width, tokens),
            level,
            parents: Vec::new(),
            idle_levels: Vec::new(),
        }
    }

    pub(super) fn rule(&self) -> RuleId {
        self.level.rules.last().copied().unwrap_or(RuleId::DUMMY)
    }

    pub(super) fn write(&mut self, text: &'a str) {
        self.write_merging(text, true);
    }

    pub(super) fn write_without_merging(&mut self, text: &'a str) {
        self.write_merging(text, false);
    }

    fn write_merging(&mut self, text: &'a str, merge_empty: bool) {
        self.emit_pending_whitespace(false, merge_empty);
        self.write_text(text, None);
        self.activate_lazy_rules();
        self.level.commit_nesting();
        self.level.after_comment = false;
    }

    pub(super) fn append(&mut self, text: &'a str) {
        if let Some(&chunk) = self.level.chunks.last() {
            self.arena.append(chunk, text);
        }
    }

    pub(super) fn write_newline(&mut self) {
        self.write_newlines(false, false, false);
    }

    pub(super) fn write_newlines(&mut self, double: bool, flush_left: bool, nest: bool) {
        self.level.pending_newlines = if double { 2 } else { 1 };
        self.level.pending_flush_left = flush_left;
        self.level.pending_nested = nest;
    }

    pub(super) fn write_space(&mut self) {
        self.level.pending_space = true;
    }

    pub(super) fn split(&mut self, nest: bool, space: bool) -> ChunkId {
        if self.level.prevent_split > 0 {
            self.level.pending_newlines = 0;
            self.level.pending_nested = false;
            if space {
                self.level.pending_space = true;
            }
            return ChunkId::DUMMY;
        }
        if self.level.pending_newlines > 0 {
            return ChunkId::DUMMY;
        }
        self.write_split(Split {
            hard: false,
            double: false,
            nest,
            space,
            merge_empty: true,
        })
    }

    pub(super) fn write_comments(
        &mut self,
        comments: &mut [Comment<'a>],
        lines_before_token: i64,
        token: &str,
    ) {
        self.settle_pending_newlines(comments, lines_before_token);
        for i in 0..comments.len() {
            let comment = comments[i];
            self.write_comment(&comment, token);
            let lines_after = match comments.get(i + 1) {
                Some(next) => next.lines_before,
                None if lines_before_token == 0 && comment.text.contains('\n') => 1,
                None => lines_before_token,
            };
            if lines_after > 0 {
                let double = self.level.pending_newlines == 2 || lines_after > 1;
                self.write_newlines(double, false, true);
            }
        }
        if let Some(last) = comments.last() {
            self.level.pending_space = self.needs_space_after_comment(last, token);
        }
        self.level.after_comment = true;
    }

    fn settle_pending_newlines(&mut self, comments: &mut [Comment<'a>], lines_before_token: i64) {
        let Some(first) = comments.first().copied() else {
            return;
        };
        if self.level.pending_newlines == 2
            && first.lines_before < 2
            && (lines_before_token > 1
                || comments[1..].iter().any(|comment| comment.lines_before > 1))
        {
            self.write_newline();
        }
        let pending = i64::from(self.level.pending_newlines);
        if lines_before_token == 0
            && pending > first.lines_before
            && comments
                .iter()
                .all(|comment| comment.kind == CommentType::InlineBlock)
        {
            comments[0].lines_before = pending;
        }
    }

    fn write_comment(&mut self, comment: &Comment<'a>, token: &str) {
        let chunk = self.chunk_for_comment(comment, token);
        let last = self.level.chunks.last().copied();
        if let Some(chunk) = chunk {
            self.level.pending_space = self.needs_space_before_comment(comment, chunk);
            if let Some(last) = last
                && self.level.pending_space
                && chunk != last
            {
                self.arena.chunk_mut(last).space_when_unsplit = true;
            }
        } else {
            if self.level.pending_newlines > 0 {
                self.level.pending_flush_left = comment.flush_left;
            } else if comment.lines_before > 0
                && (self.level.after_comment || comment.kind != CommentType::InlineBlock)
            {
                let double = self.needs_blank_line_before_comment(comment);
                self.write_newlines(double, comment.flush_left, true);
            } else if let Some(last) = last {
                self.level.pending_space = self.needs_space_before_comment(comment, last);
            }
            let double = self.needs_blank_line_before_comment(comment);
            self.emit_pending_whitespace(double, true);
        }
        self.write_text(comment.text, chunk);
    }

    pub(super) fn indent(&mut self, spaces: u32) {
        let indentation = self.level.indentation() + spaces;
        self.level.indents.push(indentation);
    }

    pub(super) fn unindent(&mut self) {
        _ = self.level.indents.pop();
    }

    pub(super) fn start_span(&mut self) {
        self.start_span_costing(cost::NORMAL);
    }

    pub(super) fn start_span_costing(&mut self, cost: u32) {
        let start = self.level.chunks.len();
        self.level.open_spans.push((start, cost));
    }

    pub(super) fn end_span(&mut self) {
        let Some((start, cost)) = self.level.open_spans.pop() else {
            return;
        };
        if start == self.level.chunks.len() {
            return;
        }
        let span = self.arena.add_span(cost);
        for &chunk in &self.level.chunks[start..] {
            self.arena.cover(chunk, span);
        }
    }

    pub(super) fn add_rule(&mut self, rule: Rule) -> RuleId {
        self.arena.add_rule(rule)
    }

    pub(super) fn start_rule(&mut self) {
        _ = self.start_new_rule(Rule::simple(cost::NORMAL));
    }

    pub(super) fn start_new_rule(&mut self, rule: Rule) -> RuleId {
        let rule = self.add_rule(rule);
        self.start_existing_rule(rule);
        rule
    }

    pub(super) fn start_hard_rule(&mut self) {
        let rule = self.arena.add_hard_rule();
        self.start_existing_rule(rule);
    }

    pub(super) fn start_existing_rule(&mut self, rule: RuleId) {
        self.activate_lazy_rules();
        self.activate_rule(rule);
    }

    fn activate_lazy_rules(&mut self) {
        if self.level.lazy_rules.is_empty() {
            return;
        }
        let mut lazy = std::mem::take(&mut self.level.lazy_rules);
        for rule in lazy.drain(..) {
            self.activate_rule(rule);
        }
        self.level.lazy_rules = lazy;
    }

    fn activate_rule(&mut self, rule: RuleId) {
        for &outer in &self.level.rules {
            if self.arena.rule(outer).splits_on_inner_rules {
                self.arena.constrain_when_split(rule, outer);
            }
        }
        self.level.rules.push(rule);
    }

    pub(super) fn start_lazy_rule(&mut self) {
        _ = self.start_new_lazy_rule(Rule::simple(cost::NORMAL));
    }

    pub(super) fn start_new_lazy_rule(&mut self, rule: Rule) -> RuleId {
        let rule = self.add_rule(rule);
        self.start_existing_lazy_rule(rule);
        rule
    }

    pub(super) fn start_existing_lazy_rule(&mut self, rule: RuleId) {
        self.level.lazy_rules.push(rule);
    }

    pub(super) fn start_lazy_hard_rule(&mut self) {
        let rule = self.arena.add_hard_rule();
        self.start_existing_lazy_rule(rule);
    }

    pub(super) fn end_rule(&mut self) {
        if self.level.lazy_rules.pop().is_none() {
            _ = self.level.rules.pop();
        }
    }

    pub(super) fn force_rules(&mut self) {
        let Some(&rule) = self.level.rules.last() else {
            return;
        };
        if self.arena.rule(rule).splits_on_inner_rules
            && self.level.hard_split_rules.last() != Some(&rule)
        {
            self.level.hard_split_rules.push(rule);
        }
    }

    pub(super) fn nest_expression(&mut self) {
        self.nest(indent::EXPRESSION);
    }

    pub(super) fn nest_expression_now(&mut self, indent: u32) {
        self.nest(indent);
        self.level.commit_nesting();
    }

    pub(super) fn nest(&mut self, indent: u32) {
        let nesting = self.arena.nest(self.level.current_nesting(), indent);
        self.level.pending_nesting = Some(nesting);
    }

    pub(super) fn unnest(&mut self) {
        self.unnest_later();
        self.level.commit_nesting();
    }

    pub(super) fn unnest_later(&mut self) {
        let current = self.level.current_nesting();
        let parent = self.arena.nestings[current.index()].parent;
        self.level.pending_nesting = Some(parent.unwrap_or(NestingId::ROOT));
    }

    pub(super) fn start_block_argument_nesting(&mut self) {
        let nesting = self.level.current_nesting();
        self.level.block_argument_nesting.push(nesting);
    }

    pub(super) fn end_block_argument_nesting(&mut self) {
        _ = self.level.block_argument_nesting.pop();
    }

    pub(super) fn start_block(&mut self, argument: Option<ChunkId>, indented: bool, space: bool) {
        let nesting = self
            .level
            .block_argument_nesting
            .last()
            .copied()
            .unwrap_or(NestingId::ROOT);
        let mut chunk = Chunk::new(self.rule(), self.level.indentation(), nesting);
        chunk.space_when_unsplit = space;
        chunk.flush_left = std::mem::take(&mut self.level.pending_flush_left);
        chunk.block = Some(BlockId::new(self.arena.blocks.len()));
        self.arena.blocks.push(Block {
            argument,
            children: Vec::new(),
            unsplit_length: 0,
            layouts: Vec::new(),
        });
        let chunk = self.arena.add_chunk(chunk);
        self.level.chunks.push(chunk);

        let level = self.idle_levels.pop().unwrap_or_else(Level::new);
        let parent = std::mem::replace(&mut self.level, level);
        self.parents.push(parent);
        if indented {
            self.indent(indent::BLOCK);
        }
        self.start_hard_rule();
        _ = self.split(false, space);
    }

    pub(super) fn end_block(&mut self, force_split: bool) {
        self.divide_chunks();
        let mut force = force_split || self.level.pending_nested;
        let first_rule = self.level.rules.first().copied();
        let mut length = 0;
        for &id in &self.level.chunks {
            let chunk = self.arena.chunk(id);
            length += chunk.length();
            if let Some(block) = chunk.block {
                length += self.arena.blocks[block.index()].unsplit_length;
            }
            force = force
                || length > self.arena.page_width
                || (self.arena.rule(chunk.rule).hardened && Some(chunk.rule) != first_rule);
        }
        let Some(parent) = self.parents.pop() else {
            return;
        };
        let mut level = std::mem::replace(&mut self.level, parent);
        let block = self
            .level
            .chunks
            .last()
            .and_then(|&chunk| self.arena.chunk(chunk).block);
        if let Some(block) = block {
            let block = &mut self.arena.blocks[block.index()];
            block.children = std::mem::take(&mut level.chunks);
            block.unsplit_length = length;
        }
        level.reset();
        self.idle_levels.push(level);
        if force {
            self.force_rules();
        }
    }

    pub(super) fn end(mut self, line_ending: &str, is_compilation_unit: bool) -> Result<String> {
        self.divide_chunks();
        self.arena
            .write_lines(&self.level.chunks, line_ending, is_compilation_unit)
    }

    pub(super) fn prevent_split(&mut self) {
        self.level.prevent_split += 1;
    }

    pub(super) fn end_prevent_split(&mut self) {
        self.level.prevent_split = self.level.prevent_split.saturating_sub(1);
    }

    fn emit_pending_whitespace(&mut self, double: bool, merge_empty: bool) {
        if self.level.pending_newlines == 0 {
            return;
        }
        _ = self.write_split(Split {
            hard: true,
            double: double || self.level.pending_newlines == 2,
            nest: self.level.pending_nested,
            space: false,
            merge_empty,
        });
    }

    fn chunk_for_comment(&self, comment: &Comment<'a>, token: &str) -> Option<ChunkId> {
        let &last = self.level.chunks.last()?;
        if comment.lines_before != 0
            || matches!(comment.kind, CommentType::Doc | CommentType::Block)
        {
            return None;
        }
        let mut chunk = last;
        if self.arena.chunk(last).is_empty()
            && self.level.chunks.len() > 1
            && (!comment.is_generic_method() || token != "(")
        {
            chunk = self.level.chunks[self.level.chunks.len() - 2];
        }
        let text = self.arena.last_text(chunk);
        if text.ends_with(',') && comment.kind == CommentType::InlineBlock {
            return None;
        }
        if text.ends_with(['(', '[']) || (text.ends_with('{') && !text.ends_with("${")) {
            return None;
        }
        Some(chunk)
    }

    fn needs_space_before_comment(&self, comment: &Comment<'a>, chunk: ChunkId) -> bool {
        let text = self.arena.last_text(chunk);
        if text.is_empty() {
            return false;
        }
        if comment.kind == CommentType::Line {
            return true;
        }
        let after_identifier = text
            .as_bytes()
            .last()
            .is_some_and(|&last| last.is_ascii_alphanumeric() || last == b'_');
        if comment.is_generic_method() && after_identifier {
            return false;
        }
        !text.ends_with(['(', '[', '{'])
    }

    fn needs_space_after_comment(&self, comment: &Comment<'a>, token: &str) -> bool {
        let at_line_start = self
            .level
            .chunks
            .last()
            .is_none_or(|&last| self.arena.chunk(last).is_empty());
        if at_line_start
            || self.level.pending_newlines > 0
            || (comment.is_generic_method() && token == "(")
        {
            return false;
        }
        !matches!(token, ")" | "]" | "}" | "," | ";" | "")
    }

    fn needs_blank_line_before_comment(&self, comment: &Comment<'a>) -> bool {
        comment.lines_before >= 2
            && self
                .level
                .chunks
                .last()
                .is_some_and(|&last| !self.arena.last_text(last).ends_with(['{', '[']))
    }

    fn write_split(&mut self, split: Split) -> ChunkId {
        let mergeable = self
            .level
            .chunks
            .last()
            .copied()
            .filter(|&last| split.merge_empty && self.arena.chunk(last).is_empty());
        let chunk = if let Some(chunk) = mergeable {
            self.merge_split(chunk, split.double);
            chunk
        } else {
            self.start_chunk(split)
        };
        if self.arena.rule(self.arena.chunk(chunk).rule).hardened {
            self.force_rules();
        }
        self.level.pending_newlines = 0;
        self.level.pending_nested = false;
        chunk
    }

    fn merge_split(&mut self, chunk: ChunkId, double: bool) {
        let chunks = &self.level.chunks;
        let opens_block = chunks.len() > 1
            && self
                .arena
                .last_text(chunks[chunks.len() - 2])
                .ends_with('{');
        let flush_left = self.level.pending_flush_left;
        let rule = self.arena.chunk(chunk).rule;
        self.arena.rule_mut(rule).hardened = true;
        let target = self.arena.chunk_mut(chunk);
        target.flush_left = flush_left;
        if double && !opens_block {
            target.is_double = true;
        }
    }

    fn write_text(&mut self, text: &'a str, chunk: Option<ChunkId>) {
        let chunk = match chunk.or_else(|| self.level.chunks.last().copied()) {
            Some(chunk) => chunk,
            None => self.start_chunk(Split {
                hard: true,
                double: false,
                nest: false,
                space: false,
                merge_empty: false,
            }),
        };
        let pending_space = std::mem::take(&mut self.level.pending_space);
        if pending_space && !self.arena.chunk(chunk).is_empty() {
            self.arena.append(chunk, " ");
        }
        self.arena.append(chunk, text);
    }

    fn start_chunk(&mut self, split: Split) -> ChunkId {
        let rule = if split.hard {
            self.arena.add_hard_rule()
        } else {
            self.rule()
        };
        let nesting = if split.nest {
            self.level.nesting
        } else {
            NestingId::ROOT
        };
        let mut chunk = Chunk::new(rule, self.level.indentation(), nesting);
        chunk.space_when_unsplit = split.space;
        chunk.is_double = split.double;
        chunk.flush_left = std::mem::take(&mut self.level.pending_flush_left);
        let chunk = self.arena.add_chunk(chunk);
        self.level.chunks.push(chunk);
        chunk
    }

    fn divide_chunks(&mut self) {
        self.harden_rules();
        for (i, &id) in self.level.chunks.iter().enumerate() {
            let chunk = *self.arena.chunk(id);
            let can_divide = i > 0
                && self.arena.rule(chunk.rule).hardened
                && !self.arena.is_nested(chunk.nesting)
                && chunk.block.is_none();
            if !can_divide {
                self.arena.chunk_mut(id).can_divide = false;
            }
        }
    }

    fn harden_rules(&mut self) {
        if self.level.hard_split_rules.is_empty() {
            return;
        }
        while let Some(id) = self.level.hard_split_rules.pop() {
            self.arena.rule_mut(id).hardened = true;
            let rule = self.arena.rule(id);
            let value = rule.fully_split_value();
            for constraint in &rule.constraints {
                let other = constraint.other;
                let target = self.arena.rule(other);
                if other != id
                    && !target.hardened
                    && self.arena.constrain(id, value, other)
                        == Some(i64::from(target.fully_split_value()))
                {
                    self.level.hard_split_rules.push(other);
                }
            }
        }
        for &chunk in &self.level.chunks {
            let rule = self.arena.chunk(chunk).rule;
            if self.arena.rule(rule).hardened {
                self.arena.chunk_mut(chunk).first_span = super::arena::NONE;
            }
        }
    }
}
