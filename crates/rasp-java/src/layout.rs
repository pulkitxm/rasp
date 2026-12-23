/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::comments::CommentsHelper;
use crate::input::{Input, Tok, TokKind};
use crate::output::Output;
use crate::text::{contains_break, first_line_width, last_line_width, width};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ops::Range;

pub(crate) const MAX_LINE_WIDTH: i32 = 1000;

pub(crate) type TokRange = (i32, i32);
pub(crate) const EMPTY_RANGE: TokRange = (-1, -1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tag(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Indent {
    Const(i32),
    If { tag: Tag, then: i32, otherwise: i32 },
}

pub(crate) const ZERO: Indent = Indent::Const(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakMode {
    Unified,
    Fill,
    Forced,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Break {
    pub mode: BreakMode,
    pub flat: &'static str,
    pub indent: Indent,
    pub tag: Option<Tag>,
}

impl Break {
    #[must_use]
    pub(crate) const fn new(mode: BreakMode, flat: &'static str, indent: Indent) -> Self {
        Self {
            mode,
            flat,
            indent,
            tag: None,
        }
    }

    #[must_use]
    pub(crate) const fn forced(indent: Indent) -> Self {
        Self::new(BreakMode::Forced, "", indent)
    }

    const fn is_forced(&self) -> bool {
        matches!(self.mode, BreakMode::Forced)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlankLine {
    Yes,
    No,
    Preserve,
    IfBroken(Vec<Tag>),
}

impl BlankLine {
    fn merge(&mut self, other: Self) {
        if let Self::IfBroken(tags) = self {
            if let Self::IfBroken(more) = other {
                tags.extend(more);
            } else {
                *self = other;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HugPoint(u32);

#[derive(Debug, Clone, Copy)]
enum Role {
    None,
    Huggable {
        point: HugPoint,
        hugged_indent: Indent,
    },
    Arguments,
}

#[derive(Debug, Clone, Copy)]
struct TokenOp {
    token: u32,
    real: bool,
    comments_indent: Indent,
    trailing_indent: Option<Indent>,
    lines: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
enum Event {
    Open(Indent, Role),
    Close,
    Break(Break),
    Token(TokenOp),
    Tok(u32),
    Space,
    Hug(HugPoint),
    Fence,
    Header { start: bool },
}

impl Event {
    const fn is_forced(&self) -> bool {
        matches!(self, Self::Break(b) if b.is_forced())
    }

    fn is_space_like(&self) -> bool {
        match self {
            Self::Space => true,
            Self::Break(b) => b.indent == ZERO && b.flat == " ",
            _ => false,
        }
    }
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug)]
pub(crate) struct LayoutBuilder<'i, 's> {
    pub input: &'i Input<'s>,
    events: Vec<Event>,
    multiline: Vec<Vec<String>>,
    next_token: usize,
    position: i64,
    pub depth: i32,
    boundary: Option<usize>,
    blank_lines: HashMap<i32, BlankLine>,
    partial_ranges: Vec<TokRange>,
    tags: u32,
    hug_points: u32,
    pub error: Option<(u32, String)>,
}

impl<'i, 's> LayoutBuilder<'i, 's> {
    #[must_use]
    pub(crate) fn new(input: &'i Input<'s>) -> Self {
        Self {
            input,
            events: Vec::with_capacity(input.tokens.len() * 4),
            multiline: Vec::new(),
            next_token: 0,
            position: i64::MIN,
            depth: 0,
            boundary: None,
            blank_lines: HashMap::new(),
            partial_ranges: Vec::new(),
            tags: 0,
            hug_points: 0,
            error: None,
        }
    }

    pub(crate) fn fail(&mut self, message: String) {
        if self.error.is_none() {
            let at = self
                .input
                .tokens
                .get(self.next_token)
                .or_else(|| self.input.tokens.last())
                .map_or(0, |token| token.tok.start);
            self.error = Some((at, message));
        }
    }

    pub(crate) const fn new_tag(&mut self) -> Tag {
        self.tags += 1;
        Tag(self.tags - 1)
    }

    pub(crate) const fn new_hug_point(&mut self) -> HugPoint {
        self.hug_points += 1;
        HugPoint(self.hug_points - 1)
    }

    pub(crate) fn check_closed(&mut self, previous: i32) {
        if self.depth != previous {
            self.fail(format!("saw {} unclosed groups", self.depth));
        }
    }

    pub(crate) fn sync(&mut self, position: u32) {
        if i64::from(position) > self.position {
            self.position = i64::from(position);
            if let Some(token) = self.input.tokens.get(self.next_token)
                && position > token.tok.start
            {
                let text = token.tok.text(self.input.source);
                self.fail(format!("the formatter did not expect `{text}` here"));
            }
        }
    }

    pub(crate) fn drain(&mut self) {
        while self.next_token < self.input.tokens.len() {
            self.push_token(false, ZERO, None, None);
        }
        self.position = i64::MAX;
        self.check_closed(0);
    }

    fn push_token(
        &mut self,
        real: bool,
        comments_indent: Indent,
        trailing_indent: Option<Indent>,
        lines: Option<u32>,
    ) {
        self.events.push(Event::Token(TokenOp {
            token: u32::try_from(self.next_token).unwrap_or(u32::MAX),
            real,
            comments_indent,
            trailing_indent,
            lines,
        }));
        self.next_token += 1;
    }

    pub(crate) fn open(&mut self, indent: Indent) {
        self.depth += 1;
        self.events.push(Event::Open(indent, Role::None));
    }

    pub(crate) fn open_huggable(&mut self, indent: Indent, hugged_indent: Indent, point: HugPoint) {
        self.depth += 1;
        self.events.push(Event::Open(
            indent,
            Role::Huggable {
                point,
                hugged_indent,
            },
        ));
    }

    pub(crate) fn open_hugged_arguments(&mut self) {
        self.depth += 1;
        self.events.push(Event::Open(ZERO, Role::Arguments));
    }

    pub(crate) fn close(&mut self) {
        self.depth -= 1;
        if self.depth < 0 {
            self.fail("saw an unopened group".to_owned());
            return;
        }
        self.events.push(Event::Close);
    }

    pub(crate) fn hug_point(&mut self, point: HugPoint) {
        self.events.push(Event::Hug(point));
    }

    pub(crate) fn header_start(&mut self) {
        self.events.push(Event::Header { start: true });
    }

    pub(crate) fn header_end(&mut self) {
        self.events.push(Event::Header { start: false });
    }

    pub(crate) fn fence_comments(&mut self) {
        self.events.push(Event::Fence);
    }

    #[must_use]
    pub(crate) fn peek(&self) -> &'s str {
        self.peek_at(0)
    }

    #[must_use]
    pub(crate) fn peek_at(&self, skip: usize) -> &'s str {
        self.input
            .tokens
            .get(self.next_token + skip)
            .map_or("", |token| token.tok.text(self.input.source))
    }

    pub(crate) fn upcoming(&self) -> impl Iterator<Item = &'i Tok> + use<'i, 's> {
        self.input.tokens[self.next_token.min(self.input.tokens.len())..]
            .iter()
            .map(|token| &token.tok)
    }

    #[must_use]
    pub(crate) fn actual_size(&self, start: u32, end: u32) -> i32 {
        let (Some(first), Some(last)) = (
            self.input.token_at(start),
            self.input.token_at(end.saturating_sub(1)),
        ) else {
            return 0;
        };
        let from = self
            .input
            .before(first)
            .iter()
            .find(|tok| tok.is_comment())
            .map_or(first.tok.start, |tok| tok.start.min(first.tok.start));
        let to = self
            .input
            .after(last)
            .iter()
            .rfind(|tok| tok.is_comment())
            .map_or(last.tok.end, |tok| tok.end.max(last.tok.end));
        to_i32(self.input.width(from, to.max(from)))
    }

    #[must_use]
    pub(crate) fn actual_column(&self, position: u32) -> u32 {
        let Some(first) = self.input.token_at(position) else {
            return 0;
        };
        let mut start = first.tok;
        for tok in self.input.before(first) {
            if contains_break(&self.input.source[tok.start as usize..first.tok.start as usize]) {
                break;
            }
            if tok.is_comment() && tok.start < start.start {
                start = *tok;
            }
        }
        start.column
    }

    pub(crate) fn guess_token(&mut self, token: &str) {
        if self.peek() == token && self.next_token < self.input.tokens.len() {
            self.push_token(true, ZERO, None, None);
        }
    }

    pub(crate) fn token(&mut self, token: &str) {
        self.token_with(token, ZERO, None);
    }

    pub(crate) fn token_with(
        &mut self,
        token: &str,
        comments_indent: Indent,
        trailing: Option<Indent>,
    ) {
        if self.expect(token) {
            self.push_token(true, comments_indent, trailing, None);
        }
    }

    fn expect(&mut self, token: &str) -> bool {
        let found = self.peek();
        if found == token && self.next_token < self.input.tokens.len() {
            return true;
        }
        self.fail(format!("expected `{token}` but found `{found}`"));
        false
    }

    pub(crate) fn multiline_token(&mut self, token: &str, lines: Vec<String>) {
        if self.expect(token) {
            let index = u32::try_from(self.multiline.len()).unwrap_or(u32::MAX);
            self.multiline.push(lines);
            self.push_token(true, ZERO, None, Some(index));
        }
    }

    pub(crate) fn op(&mut self, op: &str) {
        for (at, c) in op.char_indices() {
            self.token(&op[at..at + c.len_utf8()]);
        }
    }

    pub(crate) fn space(&mut self) {
        self.events.push(Event::Space);
    }

    pub(crate) fn push_break(&mut self, item: Break) {
        self.events.push(Event::Break(item));
    }

    pub(crate) fn break_op(&mut self, flat: &'static str) {
        self.break_with(flat, ZERO);
    }

    pub(crate) fn break_with(&mut self, flat: &'static str, indent: Indent) {
        self.push_break(Break::new(BreakMode::Unified, flat, indent));
    }

    pub(crate) fn break_to_fill(&mut self, flat: &'static str) {
        self.push_break(Break::new(BreakMode::Fill, flat, ZERO));
    }

    pub(crate) fn forced_break(&mut self) {
        self.push_break(Break::forced(ZERO));
    }

    pub(crate) fn mark_for_partial_format(&mut self) {
        let Some(boundary) = self.boundary else {
            self.boundary = Some(self.next_token);
            return;
        };
        if self.next_token == boundary {
            return;
        }
        let low = self.input.first_numbered(&self.input.tokens[boundary]);
        let high = self
            .input
            .last_numbered(&self.input.tokens[self.next_token - 1]);
        self.partial_ranges.push((index_of(&low), index_of(&high)));
        self.boundary = Some(self.next_token);
    }

    pub(crate) fn blank_line_wanted(&mut self, wanted: BlankLine) {
        if let Some(token) = self.input.tokens.get(self.next_token) {
            let index = index_of(&self.input.first_numbered(token));
            self.add_blank_line(index, wanted);
        }
    }

    #[must_use]
    pub(crate) fn build(mut self) -> Built<'s> {
        self.mark_for_partial_format();
        let events = self.splice_comments();
        let mut tree = TreeBuilder::new(self.input, std::mem::take(&mut self.multiline));
        let root = tree.build(&events);
        Built {
            docs: tree.docs,
            root,
            tags: self.tags as usize,
            blank_lines: self.blank_lines,
            partial_ranges: self.partial_ranges,
        }
    }

    fn add_blank_line(&mut self, index: i32, wanted: BlankLine) {
        match self.blank_lines.entry(index) {
            Entry::Occupied(mut existing) => existing.get_mut().merge(wanted),
            Entry::Vacant(slot) => {
                _ = slot.insert(wanted);
            }
        }
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    fn splice_comments(&mut self) -> Vec<Event> {
        let events = std::mem::take(&mut self.events);
        let mut result = Vec::with_capacity(events.len() + self.input.trivia.len() / 2);
        let pending = self.comment_events(&events);
        let mut pending = pending.into_iter().peekable();
        let mut after_forced = false;
        for (at, event) in events.iter().enumerate() {
            while let Some((_, extra)) = pending.next_if(|(index, _)| *index == at) {
                after_forced = push_suppressing_spaces(extra, after_forced, &mut result);
            }
            if after_forced && event.is_space_like() {
                continue;
            }
            result.push(*event);
            if !matches!(
                event,
                Event::Open(..) | Event::Hug(_) | Event::Fence | Event::Header { .. }
            ) {
                after_forced = event.is_forced();
            }
        }
        for (_, extra) in pending {
            after_forced = push_suppressing_spaces(extra, after_forced, &mut result);
        }
        result
    }

    fn comment_events(&mut self, events: &[Event]) -> Vec<(usize, Event)> {
        let mut out = Vec::new();
        for (at, event) in events.iter().enumerate() {
            let Event::Token(op) = event else { continue };
            let token = &self.input.tokens[op.token as usize];
            if !token.before.is_empty() {
                let mut first = at;
                while first > 0 && matches!(events[first - 1], Event::Open(..)) {
                    first -= 1;
                }
                if op.real {
                    self.add_before(op, first, &mut out);
                } else {
                    self.add_imaginary(token.before.clone(), first, &mut out);
                }
            }
            if !token.after.is_empty() {
                let mut last = at;
                while matches!(events.get(last + 1), Some(Event::Close)) {
                    last += 1;
                }
                if op.real {
                    self.add_after(op, last + 1, &mut out);
                } else {
                    for index in token.after.clone() {
                        out.push((last + 1, Event::Tok(index)));
                    }
                }
            }
        }
        out
    }

    fn add_before(&mut self, op: &TokenOp, at: usize, out: &mut Vec<(usize, Event)>) {
        let token = &self.input.tokens[op.token as usize];
        let mut newlines = 0;
        let mut space = false;
        let mut last_was_comment = false;
        let mut allow_blank = false;
        for index in token.before.clone() {
            let tok = &self.input.trivia[index as usize];
            if tok.kind == TokKind::Newline {
                newlines += 1;
            } else if tok.is_comment() {
                let line_comment = tok.kind == TokKind::LineComment;
                let javadoc = tok.is_javadoc(self.input.source);
                let mode = if line_comment {
                    BreakMode::Forced
                } else {
                    BreakMode::Unified
                };
                out.push((at, Event::Break(Break::new(mode, "", op.comments_indent))));
                out.push((at, Event::Tok(index)));
                if line_comment {
                    out.push((at, Event::Break(Break::forced(ZERO))));
                }
                if javadoc {
                    out.push((at, Event::Break(Break::forced(ZERO))));
                }
                space = !line_comment;
                newlines = 0;
                last_was_comment = true;
                allow_blank = line_comment || !javadoc;
            }
        }
        if allow_blank && newlines > 1 {
            self.add_blank_line(index_of(&token.tok), BlankLine::Yes);
        }
        if last_was_comment && newlines > 0 {
            out.push((at, Event::Break(Break::forced(ZERO))));
        } else if space {
            out.push((at, Event::Space));
        }
    }

    fn add_after(&self, op: &TokenOp, at: usize, out: &mut Vec<(usize, Event)>) {
        for index in self.input.tokens[op.token as usize].after.clone() {
            let tok = &self.input.trivia[index as usize];
            if !tok.is_comment() {
                continue;
            }
            let line_comment = tok.kind == TokKind::LineComment;
            let break_after = tok.is_javadoc(self.input.source)
                || (!line_comment && op.trailing_indent.is_some());
            out.push((
                at,
                if break_after {
                    Event::Break(Break::forced(op.trailing_indent.unwrap_or(ZERO)))
                } else {
                    Event::Space
                },
            ));
            out.push((at, Event::Tok(index)));
            if break_after || line_comment {
                out.push((at, Event::Break(Break::forced(ZERO))));
            }
        }
    }

    fn add_imaginary(&self, before: Range<u32>, at: usize, out: &mut Vec<(usize, Event)>) {
        let mut newlines = 0;
        let mut last_was_comment = false;
        for index in before {
            let tok = &self.input.trivia[index as usize];
            if tok.kind == TokKind::Newline {
                newlines += 1;
            } else if tok.is_comment() {
                newlines = 0;
                last_was_comment = true;
            }
            if last_was_comment && newlines > 0 {
                out.push((at, Event::Break(Break::forced(ZERO))));
            }
            out.push((at, Event::Tok(index)));
        }
    }
}

fn push_suppressing_spaces(event: Event, after_forced: bool, out: &mut Vec<Event>) -> bool {
    if after_forced && matches!(event, Event::Space) {
        return after_forced;
    }
    out.push(event);
    event.is_forced()
}

#[must_use]
pub(crate) fn index_of(tok: &Tok) -> i32 {
    tok.index
        .map_or(-1, |index| i32::try_from(index).unwrap_or(i32::MAX))
}

fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

pub(crate) type DocId = u32;

#[derive(Debug, Clone)]
pub(crate) struct Group {
    indent: Indent,
    children: Range<u32>,
    width: i32,
    range: TokRange,
}

#[derive(Debug)]
enum Doc<'s> {
    Text {
        text: &'s str,
        width: i32,
        range: TokRange,
    },
    Lines {
        lines: Vec<String>,
        range: TokRange,
    },
    Tok {
        tok: Tok,
        width: i32,
    },
    Space,
    Header {
        start: bool,
    },
    Hug(HugPoint),
    Break(Break),
    Group(Group),
    Choice {
        preferred: Group,
        prefix_width: i32,
        fallback: Group,
    },
}

#[derive(Debug, Default)]
struct Docs<'s> {
    source: &'s str,
    nodes: Vec<Doc<'s>>,
    children: Vec<DocId>,
}

#[derive(Debug)]
pub(crate) struct Built<'s> {
    docs: Docs<'s>,
    root: DocId,
    tags: usize,
    blank_lines: HashMap<i32, BlankLine>,
    partial_ranges: Vec<TokRange>,
}

impl<'s> Docs<'s> {
    fn push(&mut self, doc: Doc<'s>) -> DocId {
        self.nodes.push(doc);
        u32::try_from(self.nodes.len() - 1).unwrap_or(u32::MAX)
    }

    fn width(&self, id: DocId) -> i32 {
        match &self.nodes[id as usize] {
            Doc::Text { width, .. } | Doc::Tok { width, .. } => *width,
            Doc::Lines { .. } => MAX_LINE_WIDTH,
            Doc::Space => 1,
            Doc::Header { .. } | Doc::Hug(_) => 0,
            Doc::Break(item) => {
                if item.is_forced() {
                    MAX_LINE_WIDTH
                } else {
                    to_i32(item.flat.len())
                }
            }
            Doc::Group(group)
            | Doc::Choice {
                fallback: group, ..
            } => group.width,
        }
    }

    fn range(&self, id: DocId) -> TokRange {
        match &self.nodes[id as usize] {
            Doc::Text { range, .. } | Doc::Lines { range, .. } => *range,
            Doc::Tok { tok, .. } => {
                let index = index_of(tok);
                (index, index + 1)
            }
            Doc::Group(group)
            | Doc::Choice {
                fallback: group, ..
            } => group.range,
            _ => EMPTY_RANGE,
        }
    }

    fn total_width(&self, children: Range<u32>) -> i32 {
        let mut total = 0;
        for &id in &self.children[children.start as usize..children.end as usize] {
            total += self.width(id);
            if total >= MAX_LINE_WIDTH {
                return MAX_LINE_WIDTH;
            }
        }
        total
    }

    fn group(&mut self, indent: Indent, docs: &[DocId]) -> Group {
        let start = u32::try_from(self.children.len()).unwrap_or(u32::MAX);
        self.children.extend_from_slice(docs);
        let children = start..u32::try_from(self.children.len()).unwrap_or(u32::MAX);
        let range = docs.iter().fold(EMPTY_RANGE, |range, &id| {
            crate::output::union(range, self.range(id))
        });
        Group {
            indent,
            width: self.total_width(children.clone()),
            children,
            range,
        }
    }

    fn width_before(&self, group: &Group, point: HugPoint) -> Option<i32> {
        let mut total = 0;
        for &id in &self.children[group.children.start as usize..group.children.end as usize] {
            let before = match &self.nodes[id as usize] {
                Doc::Hug(found) if *found == point => Some(0),
                Doc::Group(inner)
                | Doc::Choice {
                    fallback: inner, ..
                } => self.width_before(inner, point),
                _ => None,
            };
            if let Some(before) = before {
                return Some((total + before).min(MAX_LINE_WIDTH));
            }
            total += self.width(id);
            if total >= MAX_LINE_WIDTH {
                return None;
            }
        }
        None
    }

    fn append_flat(&self, id: DocId, out: &mut String) {
        match &self.nodes[id as usize] {
            Doc::Text { text, .. } => out.push_str(text),
            Doc::Tok { tok, .. } => out.push_str(&crate::comments::flat(tok, self.source)),
            Doc::Space => out.push(' '),
            Doc::Break(item) => out.push_str(item.flat),
            Doc::Lines { .. } | Doc::Header { .. } | Doc::Hug(_) => {}
            Doc::Group(group)
            | Doc::Choice {
                fallback: group, ..
            } => self.append_group_flat(group, out),
        }
    }

    fn append_group_flat(&self, group: &Group, out: &mut String) {
        for &id in &self.children[group.children.start as usize..group.children.end as usize] {
            self.append_flat(id, out);
        }
    }
}

const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy)]
enum Item {
    Doc(DocId),
    Level(u32),
}

#[derive(Debug)]
struct Level {
    indent: Indent,
    role: Role,
    first: u32,
    last: u32,
}

struct TreeBuilder<'i, 's> {
    input: &'i Input<'s>,
    multiline: Vec<Vec<String>>,
    docs: Docs<'s>,
    levels: Vec<Level>,
    items: Vec<(Item, u32)>,
}

impl<'i, 's> TreeBuilder<'i, 's> {
    fn new(input: &'i Input<'s>, multiline: Vec<Vec<String>>) -> Self {
        Self {
            input,
            multiline,
            docs: Docs {
                source: input.source,
                ..Docs::default()
            },
            levels: Vec::new(),
            items: Vec::new(),
        }
    }

    fn open(&mut self, indent: Indent, role: Role) -> u32 {
        self.levels.push(Level {
            indent,
            role,
            first: NONE,
            last: NONE,
        });
        u32::try_from(self.levels.len() - 1).unwrap_or(NONE)
    }

    fn add(&mut self, level: u32, item: Item) {
        let index = u32::try_from(self.items.len()).unwrap_or(NONE);
        self.items.push((item, NONE));
        let level = &mut self.levels[level as usize];
        if level.first == NONE {
            level.first = index;
        } else {
            self.items[level.last as usize].1 = index;
        }
        level.last = index;
    }

    fn add_doc(&mut self, level: u32, doc: Doc<'s>) {
        let id = self.docs.push(doc);
        self.add(level, Item::Doc(id));
    }

    fn build(&mut self, events: &[Event]) -> DocId {
        let base = self.open(ZERO, Role::None);
        let mut stack = vec![base];
        let mut append = base;
        for event in events {
            let innermost = stack.last().copied().unwrap_or(base);
            match *event {
                Event::Open(indent, role) => {
                    let level = self.open(indent, role);
                    stack.push(level);
                }
                Event::Close => {
                    if stack.len() > 1 {
                        _ = stack.pop();
                    }
                    let parent = stack.last().copied().unwrap_or(base);
                    self.add(parent, Item::Level(innermost));
                }
                Event::Break(item) => {
                    append = innermost;
                    self.add_doc(append, Doc::Break(item));
                }
                Event::Token(op) => {
                    let doc = self.token_doc(op);
                    self.add_doc(append, doc);
                }
                Event::Tok(index) => {
                    let tok = self.input.trivia[index as usize];
                    let width = tok_width(&tok, self.input.source);
                    self.add_doc(append, Doc::Tok { tok, width });
                }
                Event::Hug(point) => self.add_doc(append, Doc::Hug(point)),
                Event::Fence => {}
                Event::Header { start } => self.add_doc(innermost, Doc::Header { start }),
                Event::Space => self.add_doc(append, Doc::Space),
            }
        }
        self.level(base)
    }

    fn token_doc(&mut self, op: TokenOp) -> Doc<'s> {
        let tok = &self.input.tokens[op.token as usize].tok;
        let index = index_of(tok);
        let range = (index, index + 1);
        if let Some(lines) = op.lines {
            return Doc::Lines {
                lines: std::mem::take(&mut self.multiline[lines as usize]),
                range,
            };
        }
        let text = tok.text(self.input.source);
        let width = if contains_break(text) {
            MAX_LINE_WIDTH
        } else {
            i32::try_from(tok.width).unwrap_or(i32::MAX)
        };
        Doc::Text { text, width, range }
    }

    fn level(&mut self, level: u32) -> DocId {
        let Level { indent, role, .. } = self.levels[level as usize];
        if let Role::Huggable { .. } = role {
            return self.huggable(level);
        }
        let docs = self.level_docs(level);
        let group = self.docs.group(indent, &docs);
        self.docs.push(Doc::Group(group))
    }

    fn level_docs(&mut self, level: u32) -> Vec<DocId> {
        let mut docs = Vec::new();
        let mut next = self.levels[level as usize].first;
        while next != NONE {
            let (item, following) = self.items[next as usize];
            docs.push(match item {
                Item::Doc(id) => id,
                Item::Level(inner) => self.level(inner),
            });
            next = following;
        }
        docs
    }

    fn huggable(&mut self, level: u32) -> DocId {
        let Level {
            indent,
            role,
            first,
            ..
        } = self.levels[level as usize];
        let mut fallback = Vec::new();
        let mut preferred = Vec::new();
        let mut can_hug = true;
        let mut next = first;
        while next != NONE {
            let (item, following) = self.items[next as usize];
            next = following;
            match item {
                Item::Level(inner)
                    if matches!(self.levels[inner as usize].role, Role::Arguments) =>
                {
                    let docs = self.level_docs(inner);
                    let inner_indent = self.levels[inner as usize].indent;
                    let group = self.docs.group(inner_indent, &docs);
                    fallback.push(self.docs.push(Doc::Group(group)));
                    for id in docs {
                        can_hug &= self.flatten(id, &mut preferred);
                    }
                }
                Item::Level(inner) => {
                    let id = self.level(inner);
                    fallback.push(id);
                    preferred.push(id);
                }
                Item::Doc(id) => {
                    fallback.push(id);
                    can_hug &= self.flatten(id, &mut preferred);
                }
            }
        }
        let fallback = self.docs.group(indent, &fallback);
        if let Role::Huggable {
            point,
            hugged_indent,
        } = role
            && can_hug
        {
            let preferred = self.docs.group(hugged_indent, &preferred);
            if let Some(prefix_width) = self.docs.width_before(&preferred, point) {
                return self.docs.push(Doc::Choice {
                    preferred,
                    prefix_width,
                    fallback,
                });
            }
        }
        self.docs.push(Doc::Group(fallback))
    }

    fn flatten(&mut self, id: DocId, out: &mut Vec<DocId>) -> bool {
        let Doc::Break(item) = self.docs.nodes[id as usize] else {
            out.push(id);
            return true;
        };
        out.push(self.docs.push(Doc::Text {
            text: item.flat,
            width: to_i32(item.flat.len()),
            range: EMPTY_RANGE,
        }));
        !item.is_forced()
    }
}

fn tok_width(tok: &Tok, source: &str) -> i32 {
    let text = tok.text(source);
    match first_line_width(text) {
        None => to_i32(width(&crate::comments::flat(tok, source))),
        Some(offset) if tok.is_comment() => to_i32(offset),
        Some(_) => MAX_LINE_WIDTH,
    }
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone, Copy)]
enum Action {
    Append {
        start: usize,
        end: usize,
        range: TokRange,
    },
    Newline(u32),
    IndentTo(i32),
}

#[derive(Debug, Clone, Copy)]
struct State {
    indent: i32,
    column: i32,
}

impl State {
    const fn at(self, column: i32) -> Self {
        Self { column, ..self }
    }
}

struct Trial {
    column: i32,
    line_ended: bool,
}

struct Solver<'b, 's> {
    docs: &'b Docs<'s>,
    max_width: i32,
    comments: &'b CommentsHelper<'b>,
    actions: Vec<Action>,
    text: String,
    broken_tags: Vec<bool>,
    first_line_ended: bool,
    first_line_end_column: i32,
    line_indent: i32,
    header_indents: Vec<i32>,
    trials: u32,
    saved_tags: Vec<(Tag, bool)>,
}

impl Built<'_> {
    #[expect(
        clippy::iter_over_hash_type,
        reason = "the result does not depend on the order"
    )]
    #[must_use]
    pub(crate) fn solve<'i>(
        &'i self,
        input: &'i Input<'i>,
        comments: &CommentsHelper<'_>,
        max_width: i32,
    ) -> Output<'i> {
        let mut solver = Solver {
            docs: &self.docs,
            max_width,
            comments,
            actions: Vec::with_capacity(self.docs.nodes.len()),
            text: String::with_capacity(input.source.len()),
            broken_tags: vec![false; self.tags],
            first_line_ended: false,
            first_line_end_column: 0,
            line_indent: 0,
            header_indents: Vec::new(),
            trials: 0,
            saved_tags: Vec::new(),
        };
        if let Doc::Group(root) = &self.docs.nodes[self.root as usize] {
            _ = solver.group(
                root,
                State {
                    indent: 0,
                    column: 0,
                },
            );
        }
        let mut blank_lines = vec![Some(false); input.last_index as usize + 2];
        for (index, wanted) in &self.blank_lines {
            let wanted = match wanted {
                BlankLine::Yes => Some(true),
                BlankLine::No => Some(false),
                BlankLine::Preserve => None,
                BlankLine::IfBroken(tags) => tags
                    .iter()
                    .any(|tag| solver.broken_tags[tag.0 as usize])
                    .then_some(true),
            };
            if let Some(slot) = usize::try_from(*index)
                .ok()
                .and_then(|index| blank_lines.get_mut(index))
            {
                *slot = wanted;
            }
        }
        let mut output = Output::new(input, blank_lines, &self.partial_ranges);
        for action in &solver.actions {
            match *action {
                Action::Append { start, end, range } => {
                    output.append(&solver.text[start..end], range);
                }
                Action::Newline(count) => output.newlines(count),
                Action::IndentTo(spaces) => output.indent(spaces),
            }
        }
        output.flush();
        output
    }
}

impl Solver<'_, '_> {
    fn eval(&self, indent: Indent) -> i32 {
        match indent {
            Indent::Const(value) => value,
            Indent::If {
                tag,
                then,
                otherwise,
            } => {
                if self.broken_tags[tag.0 as usize] {
                    then
                } else {
                    otherwise
                }
            }
        }
    }

    fn append(&mut self, text: &str, range: TokRange) {
        let start = self.text.len();
        self.text.push_str(text);
        self.actions.push(Action::Append {
            start,
            end: self.text.len(),
            range,
        });
    }

    fn append_flat(&mut self, group: &Group) {
        let start = self.text.len();
        self.docs.append_group_flat(group, &mut self.text);
        self.actions.push(Action::Append {
            start,
            end: self.text.len(),
            range: group.range,
        });
    }

    fn group(&mut self, group: &Group, state: State) -> State {
        if state.column + group.width <= self.max_width {
            self.append_flat(group);
            return state.at(state.column + group.width);
        }
        let inner = State {
            indent: state.indent + self.eval(group.indent),
            column: state.column,
        };
        let broken = self.broken(group, inner);
        state.at(broken.column)
    }

    fn broken(&mut self, group: &Group, mut state: State) -> State {
        let mut before = None;
        let mut previous_fits = true;
        let mut start = group.children.start;
        let mut at = start;
        loop {
            let item = if at < group.children.end {
                if let Doc::Break(item) = &self.docs.nodes[self.docs.children[at as usize] as usize]
                {
                    Some(*item)
                } else {
                    at += 1;
                    continue;
                }
            } else {
                None
            };
            (state, previous_fits) = self.segment(before, start..at, previous_fits, state);
            if self.first_line_ended || item.is_none() {
                return state;
            }
            before = item;
            at += 1;
            start = at;
        }
    }

    fn segment(
        &mut self,
        before: Option<Break>,
        segment: Range<u32>,
        previous_fits: bool,
        mut state: State,
    ) -> (State, bool) {
        let segment_width = self.docs.total_width(segment.clone());
        if let Some(item) = before {
            let taken = match item.mode {
                BreakMode::Unified | BreakMode::Forced => true,
                BreakMode::Fill => {
                    !previous_fits
                        || state.column + to_i32(item.flat.len()) + segment_width > self.max_width
                }
            };
            state = self.break_op(&item, taken, state);
            if self.first_line_ended {
                return (state, true);
            }
        }
        let fits = state.column + segment_width <= self.max_width;
        for at in segment {
            state = self.leaf(self.docs.children[at as usize], state);
            if self.first_line_ended {
                break;
            }
        }
        (state, fits)
    }

    fn break_op(&mut self, item: &Break, taken: bool, state: State) -> State {
        if let Some(tag) = item.tag {
            let slot = &mut self.broken_tags[tag.0 as usize];
            if self.trials > 0 {
                self.saved_tags.push((tag, *slot));
            }
            *slot = taken;
        }
        if taken {
            self.end_line(state.column);
            if self.first_line_ended {
                return state;
            }
            let indent = (state.indent + self.eval(item.indent)).max(0);
            self.line_indent = indent;
            self.actions.push(Action::Newline(1));
            self.actions.push(Action::IndentTo(indent));
            return state.at(indent);
        }
        self.append(item.flat, EMPTY_RANGE);
        state.at(state.column + to_i32(item.flat.len()))
    }

    fn leaf(&mut self, id: DocId, state: State) -> State {
        let docs = self.docs;
        match &docs.nodes[id as usize] {
            Doc::Group(group) => self.group(group, state),
            Doc::Choice {
                preferred,
                prefix_width,
                fallback,
            } => {
                let width = fallback.width;
                if state.column + width <= self.max_width {
                    self.append_flat(fallback);
                    return state.at(state.column + width);
                }
                if self.fits_on_next_line(fallback, state) {
                    return self.group(fallback, state);
                }
                self.choice(preferred, *prefix_width, state)
                    .unwrap_or_else(|| self.group(fallback, state))
            }
            Doc::Text { text, width, range } => {
                if let Some(first) = first_line_width(text) {
                    self.end_line(state.column + to_i32(first));
                }
                self.append(text, *range);
                state.at(state.column + width)
            }
            Doc::Lines { lines, range } => self.lines(lines, *range, state),
            Doc::Space => {
                self.append(" ", EMPTY_RANGE);
                state.at(state.column + 1)
            }
            Doc::Header { start } => {
                if *start {
                    self.header_indents.push(self.line_indent);
                } else {
                    _ = self.header_indents.pop();
                }
                state
            }
            Doc::Hug(_) | Doc::Break(_) => state,
            Doc::Tok { tok, .. } => {
                let text = self.comments.rewrite(tok, state.column);
                if let Some(first) = first_line_width(&text) {
                    self.end_line(state.column + to_i32(first));
                }
                let index = index_of(tok);
                self.append(&text, (index, index + 1));
                state.at(state.column + to_i32(last_line_width(&text)))
            }
        }
    }

    fn lines(&mut self, lines: &[String], range: TokRange, state: State) -> State {
        let Some((first, rest)) = lines.split_first() else {
            return state;
        };
        self.end_line(state.column + to_i32(width(first)));
        if self.first_line_ended {
            return state;
        }
        let indent = self.line_indent;
        self.append(first, range);
        let mut newlines = 0;
        for line in rest {
            newlines += 1;
            if line.is_empty() {
                continue;
            }
            self.actions.push(Action::Newline(newlines));
            newlines = 0;
            if indent > 0 {
                self.actions.push(Action::IndentTo(indent));
            }
            self.append(line, range);
        }
        if newlines > 0 {
            self.actions.push(Action::Newline(newlines));
        }
        state.at(state.column + MAX_LINE_WIDTH)
    }

    fn choice(&mut self, preferred: &Group, prefix_width: i32, state: State) -> Option<State> {
        let prefix_end = state.column + prefix_width;
        if prefix_end > self.max_width || self.header_indents.last() == Some(&self.line_indent) {
            return None;
        }
        let start = State {
            indent: self.line_indent,
            column: state.column,
        };
        let trial = self.first_line_end(preferred, start);
        if prefix_end > trial.column || trial.column > self.max_width {
            return None;
        }
        if self.trials > 0 && trial.line_ended {
            self.end_line(trial.column);
            return Some(state);
        }
        let end = self.group(preferred, start);
        Some(state.at(end.column))
    }

    fn fits_on_next_line(&self, fallback: &Group, state: State) -> bool {
        let mut found = None;
        for at in fallback.children.clone() {
            if let Doc::Break(item) = &self.docs.nodes[self.docs.children[at as usize] as usize] {
                if found.is_some() {
                    return false;
                }
                found = Some((at, *item));
            }
        }
        let Some((at, item)) = found else {
            return false;
        };
        if state.column + self.docs.total_width(fallback.children.start..at) > self.max_width {
            return false;
        }
        let indent = (state.indent + self.eval(fallback.indent) + self.eval(item.indent)).max(0);
        indent + self.docs.total_width(at + 1..fallback.children.end) <= self.max_width
    }

    fn first_line_end(&mut self, group: &Group, state: State) -> Trial {
        let actions = self.actions.len();
        let text = self.text.len();
        let line_indent = self.line_indent;
        let header_indents = self.header_indents.clone();
        let saved_tags = self.saved_tags.len();
        self.trials += 1;
        let end = self.group(group, state);
        self.trials -= 1;
        let trial = if self.first_line_ended {
            Trial {
                column: self.first_line_end_column,
                line_ended: true,
            }
        } else {
            Trial {
                column: end.column,
                line_ended: false,
            }
        };
        self.first_line_ended = false;
        self.line_indent = line_indent;
        self.header_indents = header_indents;
        self.actions.truncate(actions);
        self.text.truncate(text);
        for (tag, was_broken) in self.saved_tags.drain(saved_tags..).rev() {
            self.broken_tags[tag.0 as usize] = was_broken;
        }
        trial
    }

    const fn end_line(&mut self, column: i32) {
        if self.trials > 0 {
            self.first_line_ended = true;
            self.first_line_end_column = column;
        }
    }
}
