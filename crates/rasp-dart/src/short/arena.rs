use std::time::Duration;

use rasp_write::watched_time;

use super::rule::{Rule, RuleKind};
use super::splitter::Splitter;
use super::writer::Layout;

use crate::{Error, Options, Result};

pub(super) const NONE: u32 = u32::MAX;

pub(super) fn narrow(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(NONE - 1)
}

macro_rules! ids {
    ($($name:ident)*) => {
        $(
            #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
            pub(super) struct $name(u32);

            impl $name {
                pub(super) fn new(index: usize) -> Self {
                    Self(narrow(index))
                }

                pub(super) const fn index(self) -> usize {
                    self.0 as usize
                }
            }
        )*
    };
}

ids! { ChunkId RuleId NestingId BlockId }

impl ChunkId {
    pub(super) const DUMMY: Self = Self(0);
}

impl RuleId {
    pub(super) const DUMMY: Self = Self(0);
}

impl NestingId {
    pub(super) const ROOT: Self = Self(0);
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Piece<'a> {
    pub(super) text: &'a str,
    pub(super) next: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Chunk {
    pub(super) first_piece: u32,
    pub(super) last_piece: u32,
    pub(super) text_length: u32,
    pub(super) indent: u32,
    pub(super) nesting: NestingId,
    pub(super) rule: RuleId,
    pub(super) slot: u32,
    pub(super) first_span: u32,
    pub(super) block: Option<BlockId>,
    pub(super) is_double: bool,
    pub(super) flush_left: bool,
    pub(super) space_when_unsplit: bool,
    pub(super) can_divide: bool,
}

impl Chunk {
    pub(super) const fn new(rule: RuleId, indent: u32, nesting: NestingId) -> Self {
        Self {
            first_piece: NONE,
            last_piece: NONE,
            text_length: 0,
            indent,
            nesting,
            rule,
            slot: NONE,
            first_span: NONE,
            block: None,
            is_double: false,
            flush_left: false,
            space_when_unsplit: false,
            can_divide: true,
        }
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.first_piece == NONE
    }

    pub(super) fn length(&self) -> usize {
        usize::from(self.space_when_unsplit) + self.text_length as usize
    }
}

#[derive(Debug)]
pub(super) struct Block {
    pub(super) argument: Option<ChunkId>,
    pub(super) children: Vec<ChunkId>,
    pub(super) unsplit_length: usize,
    pub(super) layouts: Vec<(usize, Layout)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Nesting {
    pub(super) parent: Option<NestingId>,
    pub(super) indent: u32,
    pub(super) owner: u32,
    pub(super) local: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SpanLink {
    pub(super) span: u32,
    pub(super) next: u32,
}

#[derive(Debug)]
pub(super) struct Arena<'a> {
    pub(super) page_width: usize,
    deadline: Option<Duration>,
    most_held: usize,
    pub(super) most_output: usize,
    pub(super) chunks: Vec<Chunk>,
    pub(super) pieces: Vec<Piece<'a>>,
    pub(super) blocks: Vec<Block>,
    pub(super) rules: Vec<Rule>,
    pub(super) nestings: Vec<Nesting>,
    pub(super) span_costs: Vec<u32>,
    pub(super) span_owners: Vec<(u32, u32)>,
    pub(super) span_links: Vec<SpanLink>,
    pub(super) splitters: u32,
    pub(super) idle_splitters: Vec<Splitter>,
    held: usize,
}

impl<'a> Arena<'a> {
    pub(super) fn new(options: &Options, tokens: usize) -> Self {
        let mut hard = Rule::new(RuleKind::Simple, 0);
        hard.hardened = true;
        let mut chunks = Vec::with_capacity(tokens / 2 + 1);
        chunks.push(Chunk::new(RuleId::DUMMY, 0, NestingId::ROOT));
        let mut rules = Vec::with_capacity(tokens / 2 + 1);
        rules.push(hard);
        let mut nestings = Vec::with_capacity(tokens / 2 + 1);
        nestings.push(Nesting {
            parent: None,
            indent: 0,
            owner: 0,
            local: 0,
        });
        Self {
            page_width: options.page_width,
            deadline: options.deadline,
            most_held: options.search_memory(),
            most_output: options.most_output(),
            chunks,
            pieces: Vec::with_capacity(tokens + tokens / 2),
            blocks: Vec::new(),
            rules,
            nestings,
            span_costs: Vec::with_capacity(tokens / 4),
            span_owners: Vec::with_capacity(tokens / 4),
            span_links: Vec::with_capacity(tokens / 2),
            splitters: 0,
            idle_splitters: Vec::new(),
            held: 0,
        }
    }

    pub(super) fn check_time(&self) -> Result<()> {
        if self.deadline.is_some_and(|end| watched_time() >= end) {
            return Err(Error::TimedOut);
        }
        Ok(())
    }

    pub(super) fn hold(&mut self, bytes: usize) -> Result<()> {
        self.held += bytes;
        if self.held > self.most_held {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    pub(super) fn release(&mut self, bytes: usize) {
        self.held = self.held.saturating_sub(bytes);
    }

    pub(super) fn chunk(&self, id: ChunkId) -> &Chunk {
        &self.chunks[id.index()]
    }

    pub(super) fn chunk_mut(&mut self, id: ChunkId) -> &mut Chunk {
        &mut self.chunks[id.index()]
    }

    pub(super) fn rule(&self, id: RuleId) -> &Rule {
        &self.rules[id.index()]
    }

    pub(super) fn rule_mut(&mut self, id: RuleId) -> &mut Rule {
        &mut self.rules[id.index()]
    }

    pub(super) fn add_chunk(&mut self, chunk: Chunk) -> ChunkId {
        self.chunks.push(chunk);
        ChunkId::new(self.chunks.len() - 1)
    }

    pub(super) fn add_rule(&mut self, rule: Rule) -> RuleId {
        self.rules.push(rule);
        RuleId::new(self.rules.len() - 1)
    }

    pub(super) fn add_hard_rule(&mut self) -> RuleId {
        let mut rule = Rule::new(RuleKind::Simple, 0);
        rule.hardened = true;
        self.add_rule(rule)
    }

    pub(super) fn nest(&mut self, parent: NestingId, indent: u32) -> NestingId {
        self.nestings.push(Nesting {
            parent: Some(parent),
            indent,
            owner: 0,
            local: 0,
        });
        NestingId::new(self.nestings.len() - 1)
    }

    pub(super) fn is_nested(&self, nesting: NestingId) -> bool {
        self.nestings[nesting.index()].parent.is_some()
    }

    pub(super) fn append(&mut self, chunk: ChunkId, text: &'a str) {
        if text.is_empty() {
            return;
        }
        let piece = narrow(self.pieces.len());
        self.pieces.push(Piece { text, next: NONE });
        let length = if text.is_ascii() {
            text.len()
        } else {
            text.chars().map(char::len_utf16).sum()
        };
        let target = &mut self.chunks[chunk.index()];
        target.text_length = target.text_length.saturating_add(narrow(length));
        let previous = std::mem::replace(&mut target.last_piece, piece);
        if previous == NONE {
            target.first_piece = piece;
        } else {
            self.pieces[previous as usize].next = piece;
        }
    }

    pub(super) fn last_text(&self, chunk: ChunkId) -> &'a str {
        let piece = self.chunk(chunk).last_piece;
        self.pieces.get(piece as usize).map_or("", |last| last.text)
    }

    pub(super) fn write_text(&self, chunk: &Chunk, out: &mut String) {
        let mut next = chunk.first_piece;
        while let Some(piece) = self.pieces.get(next as usize) {
            out.push_str(piece.text);
            next = piece.next;
        }
    }

    pub(super) fn add_span(&mut self, cost: u32) -> u32 {
        self.span_costs.push(cost);
        self.span_owners.push((0, 0));
        narrow(self.span_costs.len() - 1)
    }

    pub(super) fn cover(&mut self, chunk: ChunkId, span: u32) {
        let target = &mut self.chunks[chunk.index()];
        if self.rules[target.rule.index()].hardened {
            return;
        }
        let link = narrow(self.span_links.len());
        self.span_links.push(SpanLink {
            span,
            next: target.first_span,
        });
        target.first_span = link;
    }

    pub(super) fn before_argument(&mut self, rule: RuleId, chunk: ChunkId) {
        let argument = self.rules[rule.index()].add_argument();
        self.assign_slot(rule, chunk, argument);
    }

    pub(super) fn add_combinator(&mut self, rule: RuleId, chunk: ChunkId) {
        self.rules[rule.index()].add_combinator();
        self.assign_slot(rule, chunk, 0);
    }

    pub(super) fn add_name(&mut self, rule: RuleId, chunk: ChunkId) {
        let combinators = self.rules[rule.index()].combinators();
        self.assign_slot(rule, chunk, combinators);
    }

    fn assign_slot(&mut self, rule: RuleId, chunk: ChunkId, slot: u32) {
        let target = &mut self.chunks[chunk.index()];
        if chunk != ChunkId::DUMMY && target.rule == rule {
            target.slot = slot;
        }
    }

    pub(super) fn constrain_when_split(&mut self, rule: RuleId, other: RuleId) {
        self.rule_mut(rule).constrain_when_split(other);
    }

    pub(super) fn add_named_constraints(&mut self, positional: RuleId, named: RuleId) {
        let full = self.rule(positional).fully_split_value();
        self.rule_mut(positional).add_named_constraints(full, named);
    }

    pub(super) fn constrain(&self, rule: RuleId, value: u32, other: RuleId) -> Option<i64> {
        self.rule(rule)
            .constrain(value, other, self.rule(other).fully_split_value())
    }
}
