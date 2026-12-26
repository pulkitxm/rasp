use std::cell::Cell;
use std::collections::{BTreeSet, HashSet};

use crate::budget::{Budget, Limit};
use crate::kind::{
    ARROW, BLOCK, BLOCK_COMMENT, COLON, COMMENTS, CONSTRUCTOR_DELEGATION_CALL,
    CONSTRUCTOR_DELEGATION_REFERENCE, DANGLING_NEWLINE, DOT, ELVIS, EOF, EOL_COMMENT,
    ERROR_ELEMENT, ERROR_SAFE_ACCESS, EXCL, EXCLEXCL, IDENTIFIER, KDOC, Kind, KindSet,
    LAMBDA_EXPRESSION, LBRACE, LPAR, OR, QUEST, RBRACE, RPAR, SAFE_ACCESS, SHEBANG_COMMENT,
    WHITE_SPACE,
};
use crate::lexer::{Tokens, lex, offset};
use crate::tree::{Node, Tree};

const NONE: u32 = u32::MAX;

const FREE_STEPS: u64 = 8_000_000;

const STEPS_PER_TOKEN: u64 = 100;

const JOINED: KindSet = KindSet::new(&[SAFE_ACCESS, ERROR_SAFE_ACCESS, ELVIS, EXCLEXCL]);

fn lists_before_arrows(kinds: &[Kind]) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut open = Vec::new();
    let mut closed = None;
    for (index, kind) in kinds.iter().enumerate() {
        if *kind == WHITE_SPACE || COMMENTS.contains(*kind) {
            continue;
        }
        if *kind == ARROW {
            found.extend(closed);
        }
        closed = if *kind == RPAR { open.pop() } else { None };
        if *kind == LPAR {
            open.push(index);
        }
    }
    found
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Binder {
    First,
    Last,
    PrecedingComments,
    PrecedingDocComments,
    TrailingComments,
    AllPrecedingComments,
    AllTrailingComments,
    Shebang,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Start,
    Collapsed,
    Done,
    Error,
    Dropped,
}

#[derive(Clone, Copy)]
struct Event {
    prev: u32,
    next: u32,
    lexeme: u32,
    info: u32,
    kind: Kind,
    tag: Tag,
    binder: Binder,
}

const NO_EVENT: Event = Event {
    prev: NONE,
    next: NONE,
    lexeme: 0,
    info: NONE,
    kind: ERROR_ELEMENT,
    tag: Tag::Dropped,
    binder: Binder::First,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Marker(u32);

fn is_trivia(kind: Kind) -> bool {
    kind == WHITE_SPACE || COMMENTS.contains(kind)
}

fn line_breaks(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count()
}

pub struct Builder<'a> {
    pub text: &'a str,
    pub tokens: Tokens,
    original: Vec<Kind>,
    remapped: BTreeSet<usize>,
    before_arrow: Option<HashSet<usize>>,
    events: Vec<Event>,
    messages: Vec<&'static str>,
    head: u32,
    tail: u32,
    begin: usize,
    end: usize,
    current: usize,
    checked: bool,
    limit: Option<u32>,
    newlines: Vec<bool>,
    joining: Vec<bool>,
    budget: u64,
    limits: Budget,
    failed: Cell<bool>,
}

pub struct Frame {
    node: Node,
    cursor: u32,
    end: usize,
    inserted: usize,
    previous: usize,
    last_error: u32,
    collapsed: Option<(u32, usize)>,
    first_event: usize,
    first_message: usize,
}

pub struct Chunk {
    pub kind: Kind,
    pub begin: usize,
    pub end: usize,
}

pub trait Leaves {
    fn leaf(&mut self, tree: &mut Tree, kind: Kind, range: (usize, usize)) -> Node;
}

pub struct Output<'o, L> {
    pub tree: &'o mut Tree,
    pub stack: &'o mut Vec<Node>,
    pub leaves: &'o mut L,
}

impl<'a> Builder<'a> {
    pub fn new(text: &'a str, limits: Budget) -> Self {
        Self {
            text,
            tokens: Tokens::default(),
            original: Vec::new(),
            remapped: BTreeSet::new(),
            before_arrow: None,
            events: Vec::new(),
            messages: Vec::new(),
            head: NONE,
            tail: NONE,
            begin: 0,
            end: 0,
            current: 0,
            checked: false,
            limit: None,
            newlines: vec![true],
            joining: vec![true],
            budget: 0,
            limits,
            failed: Cell::new(false),
        }
    }

    pub fn start(&mut self, joining: bool) {
        self.original.clear();
        self.original.extend_from_slice(&self.tokens.kinds);
        self.remapped.clear();
        self.before_arrow = None;
        self.budget = FREE_STEPS + STEPS_PER_TOKEN * self.tokens.len() as u64;
        self.failed.set(false);
        self.events.clear();
        self.messages.clear();
        self.reset(0, self.tokens.len(), joining);
    }

    pub fn enter(&mut self, begin: usize, mut end: usize) {
        for index in self.remapped.extract_if(begin..end, |_| true) {
            match (self.tokens.kinds.get_mut(index), self.original.get(index)) {
                (Some(kind), Some(original)) => *kind = *original,
                _ => self.failed.set(true),
            }
        }
        let kinds = self.kinds(begin, end).iter().rev();
        end -= kinds.take_while(|kind| **kind == DANGLING_NEWLINE).count();
        self.reset(begin, end, true);
    }

    fn reset(&mut self, begin: usize, end: usize, joining: bool) {
        self.begin = begin;
        self.end = end;
        self.current = begin;
        self.checked = false;
        self.limit = None;
        self.head = NONE;
        self.tail = NONE;
        self.newlines.clear();
        self.newlines.push(true);
        self.joining.clear();
        self.joining.push(joining);
    }

    #[cold]
    pub fn fail(&self) {
        self.failed.set(true);
    }

    pub const fn has_failed(&self) -> bool {
        self.failed.get()
    }

    fn token(&self, index: usize) -> Kind {
        self.tokens.kinds.get(index).copied().unwrap_or_else(|| {
            self.fail();
            EOF
        })
    }

    fn kinds(&self, begin: usize, end: usize) -> &[Kind] {
        self.tokens.kinds.get(begin..end).unwrap_or_else(|| {
            self.fail();
            &[]
        })
    }

    fn token_start(&self, index: usize) -> u32 {
        self.tokens.starts.get(index).copied().unwrap_or_else(|| {
            self.fail();
            NONE
        })
    }

    pub fn slice(&self, start: usize, end: usize) -> &'a str {
        self.text.get(start..end).unwrap_or_else(|| {
            self.fail();
            ""
        })
    }

    fn token_text(&self, index: usize) -> &'a str {
        self.slice(
            self.token_start(index) as usize,
            self.token_start(index + 1) as usize,
        )
    }

    fn event(&self, id: u32) -> Event {
        self.events.get(id as usize).copied().unwrap_or_else(|| {
            self.fail();
            NO_EVENT
        })
    }

    fn change(&mut self, id: u32, change: impl FnOnce(&mut Event)) {
        match self.events.get_mut(id as usize) {
            Some(event) => change(event),
            None => self.fail(),
        }
    }

    fn message(&self, index: u32) -> &'static str {
        self.messages
            .get(index as usize)
            .copied()
            .unwrap_or_else(|| {
                self.fail();
                ""
            })
    }

    fn shift(&self, mut index: usize) -> usize {
        while index < self.end && is_trivia(self.token(index)) {
            index += 1;
        }
        index
    }

    fn at_end(&mut self) -> bool {
        if !self.checked {
            self.checked = true;
            self.current = self.shift(self.current);
        }
        self.current >= self.end || self.failed.get()
    }

    pub fn eof(&mut self) -> bool {
        self.at_end()
            || self
                .limit
                .is_some_and(|limit| self.token_start(self.current) >= limit)
    }

    pub const fn set_limit(&mut self, limit: Option<u32>) -> Option<u32> {
        std::mem::replace(&mut self.limit, limit)
    }

    pub fn offset(&mut self) -> u32 {
        let index = if self.at_end() {
            self.end
        } else {
            self.current
        };
        self.token_start(index)
    }

    pub const fn index(&self) -> usize {
        self.current
    }

    pub fn soft(&self) -> Kind {
        self.tokens
            .soft
            .get(self.current)
            .copied()
            .unwrap_or(IDENTIFIER)
    }

    pub fn current_text(&mut self) -> &'a str {
        if self.eof() {
            ""
        } else {
            self.token_text(self.current)
        }
    }

    fn joins(&self) -> bool {
        self.joining.last().copied().unwrap_or(false)
    }

    pub fn is_list_before_arrow(&mut self) -> bool {
        let kinds = &self.tokens.kinds;
        let lists = self
            .before_arrow
            .get_or_insert_with(|| lists_before_arrows(kinds));
        self.limit.is_none() && lists.contains(&self.current)
    }

    pub fn raw_forward(&self, steps: usize) -> Kind {
        let index = self.current + steps;
        if index < self.end {
            self.token(index)
        } else {
            EOF
        }
    }

    pub fn raw_back(&self, steps: usize) -> Kind {
        match self.current.checked_sub(steps) {
            Some(index) if index >= self.begin => self.token(index),
            _ => EOF,
        }
    }

    pub fn previous_text(&self) -> &'a str {
        self.current
            .checked_sub(1)
            .map_or("", |index| self.token_text(index))
    }

    fn joined(&self, kind: Kind, steps: usize) -> Kind {
        match (kind, self.raw_forward(steps)) {
            (QUEST, DOT) => SAFE_ACCESS,
            (QUEST, COLON) => ELVIS,
            (EXCL, EXCL) => EXCLEXCL,
            (OR, DOT) => ERROR_SAFE_ACCESS,
            _ => kind,
        }
    }

    fn kind_ignoring_limit(&mut self) -> Kind {
        if self.at_end() {
            return EOF;
        }
        let kind = self.token(self.current);
        if matches!(kind, QUEST | EXCL | OR) && self.joins() {
            self.joined(kind, 1)
        } else {
            kind
        }
    }

    pub fn kind(&mut self) -> Kind {
        if self.eof() {
            EOF
        } else {
            self.kind_ignoring_limit()
        }
    }

    fn index_ahead(&self, steps: usize) -> usize {
        let mut index = self.shift(self.current);
        for _ in 0..steps {
            index = self.shift((index + 1).min(self.end));
        }
        index
    }

    fn raw_look_ahead(&self, steps: usize) -> Kind {
        let index = self.index_ahead(steps);
        if index < self.end && !self.failed.get() {
            self.token(index)
        } else {
            EOF
        }
    }

    pub fn look_ahead(&mut self, steps: usize) -> Kind {
        if let Some(limit) = self.limit {
            if self.eof() || self.token_start(self.index_ahead(steps)) >= limit {
                return EOF;
            }
            return self.raw_look_ahead(steps);
        }
        if !self.joins() {
            return self.raw_look_ahead(steps);
        }
        if JOINED.contains(self.kind()) {
            return self.raw_look_ahead(steps + 1);
        }
        self.joined(self.raw_look_ahead(steps), 2)
    }

    pub fn remap(&mut self, kind: Kind) {
        match self.tokens.kinds.get_mut(self.current) {
            Some(current) => {
                *current = kind;
                self.remapped.insert(self.current);
            }
            None => self.fail(),
        }
    }

    fn raw_advance(&mut self) {
        if self.at_end() {
            return;
        }
        self.spend();
        self.checked = false;
        self.current += 1;
    }

    fn spend(&mut self) {
        match self.budget.checked_sub(1) {
            Some(budget) => self.budget = budget,
            None => self.fail(),
        }
        if self.step(0).is_err() {
            self.fail();
        }
    }

    fn step(&mut self, memory: usize) -> Result<(), Limit> {
        let (tokens, events) = (self.tokens.memory(), self.events.capacity());
        self.limits
            .step(|| memory + tokens + events * size_of::<Event>())
    }

    pub fn lex(&mut self, start: usize, end: usize) {
        let text = self.slice(start, end);
        lex(text, start, &mut self.tokens, &mut self.limits);
    }

    pub const fn limits(&mut self) -> &mut Budget {
        &mut self.limits
    }

    pub fn advance(&mut self) {
        let kind = self.kind_ignoring_limit();
        if JOINED.contains(kind) {
            let marker = self.mark();
            self.raw_advance();
            self.raw_advance();
            self.collapse(marker, kind);
        } else {
            self.raw_advance();
        }
    }

    pub const fn jump(&mut self, index: usize) {
        self.current = index;
        self.checked = false;
    }

    pub fn closing_brace(&self, closing: &[u32]) -> usize {
        let limit = self.limit.map_or(self.end, |limit| {
            self.tokens
                .starts
                .partition_point(|start| *start < limit)
                .min(self.end)
        });
        let mut index = self.current;
        while index < limit {
            match self.token(index) {
                RBRACE => return index + 1,
                LBRACE => {
                    let closing = closing.get(index).copied().unwrap_or(NONE);
                    index = (closing as usize).saturating_add(1);
                }
                _ => index += 1,
            }
        }
        limit.max(self.current)
    }

    pub fn newline_before(&mut self) -> bool {
        if !self.newlines.last().copied().unwrap_or(false) {
            return false;
        }
        if self.at_end() {
            return true;
        }
        let mut index = self.current;
        while index > self.begin {
            index -= 1;
            let kind = self.token(index);
            if kind == WHITE_SPACE {
                if self.token_text(index).contains('\n') {
                    return true;
                }
            } else if !COMMENTS.contains(kind) {
                return false;
            }
        }
        false
    }

    pub fn push_newlines(&mut self, enabled: bool) {
        self.newlines.push(enabled);
    }

    pub fn pop_newlines(&mut self) {
        self.newlines.pop();
    }

    pub const fn newlines_depth(&self) -> usize {
        self.newlines.len()
    }

    pub fn push_joining(&mut self, enabled: bool) {
        self.joining.push(enabled);
    }

    pub fn pop_joining(&mut self) {
        self.joining.pop();
    }

    fn link(&mut self, prev: u32, next: u32) {
        if prev == NONE {
            self.head = next;
        } else {
            self.change(prev, |event| event.next = next);
        }
        if next == NONE {
            self.tail = prev;
        } else {
            self.change(next, |event| event.prev = prev);
        }
    }

    fn insert(&mut self, mut event: Event, before: u32) -> u32 {
        let id = offset(self.events.len());
        let prev = if before == NONE {
            self.tail
        } else {
            self.event(before).prev
        };
        event.prev = prev;
        event.next = before;
        self.events.push(event);
        self.link(prev, id);
        self.link(id, before);
        id
    }

    fn unlink(&mut self, id: u32) {
        self.change(id, |event| event.tag = Tag::Dropped);
        let Event { prev, next, .. } = self.event(id);
        self.link(prev, next);
    }

    fn new_start(&mut self, lexeme: u32, before: u32) -> Marker {
        let event = Event {
            prev: NONE,
            next: NONE,
            lexeme,
            info: NONE,
            kind: ERROR_ELEMENT,
            tag: Tag::Start,
            binder: Binder::Last,
        };
        Marker(self.insert(event, before))
    }

    pub fn mark(&mut self) -> Marker {
        if self.head != NONE {
            self.current = self.shift(self.current);
        }
        self.spend();
        self.new_start(offset(self.current), NONE)
    }

    pub fn precede(&mut self, marker: Marker) -> Marker {
        self.new_start(self.event(marker.0).lexeme, marker.0)
    }

    pub fn drop(&mut self, marker: Marker) {
        let done = self.event(marker.0).info;
        if done != NONE {
            self.unlink(done);
        }
        self.unlink(marker.0);
        self.release();
    }

    fn release(&mut self) {
        while self
            .events
            .last()
            .is_some_and(|event| event.tag == Tag::Dropped)
        {
            self.events.pop();
        }
    }

    pub fn rollback(&mut self, marker: Marker) {
        let Event { prev, lexeme, .. } = self.event(marker.0);
        self.current = lexeme as usize;
        self.checked = true;
        let mut id = marker.0;
        while id != NONE {
            self.change(id, |event| event.tag = Tag::Dropped);
            id = self.event(id).next;
        }
        self.link(prev, NONE);
        self.release();
    }

    fn finish(&mut self, marker: Marker, kind: Kind, message: u32) {
        let begin = self.event(marker.0).lexeme as usize;
        let left_bound = matches!(
            kind,
            ERROR_ELEMENT | CONSTRUCTOR_DELEGATION_CALL | CONSTRUCTOR_DELEGATION_REFERENCE
        );
        let empty = left_bound
            && self
                .kinds(begin, self.current)
                .iter()
                .all(|kind| is_trivia(*kind));
        let event = Event {
            prev: NONE,
            next: NONE,
            lexeme: offset(self.current),
            info: message,
            kind,
            tag: Tag::Done,
            binder: Binder::First,
        };
        let done = self.insert(event, NONE);
        self.change(marker.0, |start| {
            start.kind = kind;
            start.info = done;
            if empty {
                start.binder = Binder::First;
            }
        });
    }

    pub fn done(&mut self, marker: Marker, kind: Kind) {
        self.finish(marker, kind, NONE);
    }

    pub fn collapse(&mut self, marker: Marker, kind: Kind) {
        self.finish(marker, kind, NONE);
        self.change(marker.0, |start| start.tag = Tag::Collapsed);
    }

    fn new_message(&mut self, message: &'static str) -> u32 {
        let index = offset(self.messages.len());
        self.messages.push(message);
        index
    }

    pub fn error_marker(&mut self, marker: Marker, message: &'static str) {
        let message = self.new_message(message);
        self.finish(marker, ERROR_ELEMENT, message);
    }

    pub fn error(&mut self, message: &'static str) {
        let lexeme = offset(self.current);
        if self.tail != NONE {
            let last = self.event(self.tail);
            if last.tag == Tag::Error && last.lexeme == lexeme {
                return;
            }
        }
        let info = self.new_message(message);
        let event = Event {
            prev: NONE,
            next: NONE,
            lexeme,
            info,
            kind: ERROR_ELEMENT,
            tag: Tag::Error,
            binder: Binder::First,
        };
        self.insert(event, NONE);
    }

    pub fn bind_start(&mut self, marker: Marker, binder: Binder) {
        self.change(marker.0, |start| start.binder = binder);
    }

    pub fn bind_end(&mut self, marker: Marker, binder: Binder) {
        let done = self.event(marker.0).info;
        if done != NONE {
            self.change(done, |event| event.binder = binder);
        }
    }

    fn edge(&self, binder: Binder, begin: usize, end: usize) -> usize {
        let kinds = self.kinds(begin, end);
        match binder {
            Binder::First => begin,
            Binder::Last => end,
            Binder::PrecedingComments => self.preceding_comments(begin, end),
            Binder::PrecedingDocComments => kinds
                .iter()
                .rposition(|kind| *kind == KDOC)
                .map_or(end, |index| begin + index),
            Binder::TrailingComments => self.trailing_comments(begin, end),
            Binder::AllPrecedingComments => {
                begin + usize::from(kinds.first() == Some(&WHITE_SPACE))
            }
            Binder::AllTrailingComments => end - usize::from(kinds.last() == Some(&WHITE_SPACE)),
            Binder::Shebang => {
                if kinds.first() == Some(&SHEBANG_COMMENT) {
                    begin + 1 + usize::from(kinds.get(1) == Some(&WHITE_SPACE))
                } else {
                    begin
                }
            }
        }
    }

    fn preceding_comments(&self, begin: usize, end: usize) -> usize {
        let kinds = self.kinds(begin, end);
        if let Some(index) = kinds.iter().rposition(|kind| *kind == KDOC) {
            return begin + index;
        }
        let mut result = end;
        for (index, kind) in (begin..end).zip(kinds).rev() {
            let starts_line = || {
                index.checked_sub(1).is_some_and(|previous| {
                    self.token(previous) == WHITE_SPACE && self.token_text(previous).contains('\n')
                })
            };
            if *kind == WHITE_SPACE {
                if line_breaks(self.token_text(index)) > 1 {
                    break;
                }
            } else if index == begin || starts_line() {
                result = index;
            }
        }
        result
    }

    fn trailing_comments(&self, begin: usize, end: usize) -> usize {
        let mut result = begin;
        for (index, kind) in (begin..end).zip(self.kinds(begin, end)) {
            match *kind {
                WHITE_SPACE if self.token_text(index).contains('\n') => break,
                WHITE_SPACE => {}
                EOL_COMMENT | BLOCK_COMMENT => result = index + 1,
                _ => break,
            }
        }
        result
    }

    fn balance(&self, event: &Event, previous: usize) -> usize {
        let lexeme = event.lexeme as usize;
        let mut begin = lexeme.max(previous);
        let before = self.kinds(previous, begin).iter().rev();
        begin -= before.take_while(|kind| is_trivia(**kind)).count();
        let end = self.shift(lexeme);
        if begin < end {
            self.edge(event.binder, begin, end)
        } else {
            lexeme.max(begin)
        }
    }

    pub const fn sizes(&self) -> (usize, usize) {
        (self.events.len(), self.messages.len())
    }

    pub fn frame(&self, node: Node, (first_event, first_message): (usize, usize)) -> Frame {
        let root = self.event(self.head);
        Frame {
            node,
            cursor: root.next,
            end: self.end,
            inserted: root.lexeme as usize,
            previous: root.lexeme as usize,
            last_error: NONE,
            collapsed: None,
            first_event,
            first_message,
        }
    }

    pub fn bind<L: Leaves>(&mut self, frame: &mut Frame, out: &mut Output<'_, L>) -> Option<Chunk> {
        self.end = frame.end;
        loop {
            if self.step(out.tree.memory()).is_err() {
                return None;
            }
            let id = frame.cursor;
            let event = self.event(id);
            if event.next == NONE {
                self.insert_leaves(frame, event.lexeme as usize, out);
                self.events.truncate(frame.first_event);
                self.messages.truncate(frame.first_message);
                return None;
            }
            frame.cursor = event.next;
            let position = self.balance(&event, frame.previous);
            frame.previous = position;
            let Some((done, begin)) = frame.collapsed else {
                self.insert_leaves(frame, position, out);
                self.apply(frame, &event, position, out);
                continue;
            };
            if event.tag == Tag::Error {
                frame.last_error = offset(position);
            } else if done == id {
                frame.collapsed = None;
                frame.inserted = position;
                if matches!(event.kind, BLOCK | LAMBDA_EXPRESSION) {
                    return Some(Chunk {
                        kind: event.kind,
                        begin,
                        end: position,
                    });
                }
                let range = (
                    self.token_start(begin) as usize,
                    self.token_start(position) as usize,
                );
                let node = out.leaves.leaf(out.tree, event.kind, range);
                out.tree.append(frame.node, node);
            }
        }
    }

    fn apply<L: Leaves>(
        &self,
        frame: &mut Frame,
        event: &Event,
        position: usize,
        out: &mut Output<'_, L>,
    ) {
        match event.tag {
            Tag::Dropped => {}
            Tag::Start => {
                out.stack.push(frame.node);
                let message = self.event(event.info).info;
                frame.node = if message == NONE {
                    out.tree.new_composite(event.kind)
                } else {
                    out.tree.new_error(event.kind, self.message(message))
                };
            }
            Tag::Collapsed => frame.collapsed = Some((event.info, position)),
            Tag::Done => {
                if let Some(parent) = out.stack.pop() {
                    out.tree.append(parent, frame.node);
                    frame.node = parent;
                }
            }
            Tag::Error => {
                if frame.last_error != offset(position) {
                    frame.last_error = offset(position);
                    let message = self.message(event.info);
                    let node = out.tree.new_error(ERROR_ELEMENT, message);
                    out.tree.append(frame.node, node);
                }
            }
        }
    }

    fn insert_leaves<L: Leaves>(&self, frame: &mut Frame, end: usize, out: &mut Output<'_, L>) {
        while frame.inserted < end {
            let index = frame.inserted;
            let start = self.token_start(index) as usize;
            let stop = self.token_start(index + 1) as usize;
            if start < stop {
                let kind = self.token(index);
                let node = out.leaves.leaf(out.tree, kind, (start, stop));
                out.tree.append(frame.node, node);
            }
            frame.inserted += 1;
        }
    }
}

impl Frame {
    pub const fn node(&self) -> Node {
        self.node
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(text: &str) -> Builder<'_> {
        let mut builder = Builder::new(text, crate::budget::Budget::default());
        builder.lex(0, text.len());
        builder.start(false);
        builder
    }

    fn fails(work: impl FnOnce(&mut Builder<'_>)) -> bool {
        let mut builder = started("a \u{e9}");
        let marker = builder.mark();
        builder.advance();
        builder.done(marker, BLOCK);
        assert!(!builder.has_failed());
        work(&mut builder);
        builder.has_failed()
    }

    #[test]
    fn an_unknown_marker_stops_the_parser() {
        let unknown = Marker(1000);
        assert!(fails(|builder| builder.done(unknown, BLOCK)));
        assert!(fails(|builder| builder.drop(unknown)));
        assert!(fails(|builder| builder.rollback(unknown)));
        assert!(fails(|builder| _ = builder.precede(unknown)));
        assert!(fails(|builder| builder.bind_end(unknown, Binder::Last)));
        assert!(fails(|builder| builder.bind_start(unknown, Binder::Last)));
    }

    #[test]
    fn a_token_outside_the_code_stops_the_parser() {
        assert!(fails(|builder| {
            builder.jump(1000);
            builder.remap(IDENTIFIER);
        }));
        assert!(fails(|builder| assert_eq!(builder.slice(3, 9), "")));
        assert!(fails(|builder| assert_eq!(builder.slice(0, 3), "")));
        assert!(!fails(|builder| {
            builder.jump(1000);
            assert_eq!(builder.kind(), EOF);
            assert_eq!(builder.look_ahead(3), EOF);
            assert_eq!(builder.raw_back(1000), IDENTIFIER);
        }));
    }
}
