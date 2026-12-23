use super::levels::{Levels, Steps};
use crate::ast::{Data, Id};
use crate::lint::{File, Finding};
use crate::token::{Keyword, Token, TokenKind};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub(super) struct Parent {
    pub line: usize,
    pub same: Levels,
    pub call: Levels,
    pub levels: Levels,
    pub lambda: Levels,
    pub extra: Option<Levels>,
    pub is_call: bool,
}

impl Parent {
    pub(super) fn shifted(&self, step: i32) -> Self {
        Self {
            levels: self.levels.plus(step),
            ..self.clone()
        }
    }
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone, Copy)]
pub(super) enum Place {
    Plain,
    Result { switches: bool },
    Assigned,
    Operand,
    Choice { depth: i32, assigned: bool },
}

impl Place {
    const fn below(self, data: &Data<'_>) -> Self {
        match (self, data) {
            (
                _,
                Data::Parenthesized { .. }
                | Data::MemberSelect { .. }
                | Data::MethodInvocation { .. },
            ) if !matches!(self, Self::Operand) => self,
            (Self::Operand, Data::Parenthesized { .. }) => self,
            (Self::Result { .. }, Data::Conditional { .. }) => Self::Choice {
                depth: 1,
                assigned: false,
            },
            (Self::Assigned, Data::Conditional { .. }) => Self::Choice {
                depth: 1,
                assigned: true,
            },
            (Self::Choice { depth, .. }, Data::Conditional { .. }) => Self::Choice {
                depth: depth + 1,
                assigned: false,
            },
            (Self::Assigned, _) => Self::Operand,
            _ => Self::Plain,
        }
    }

    pub(super) const fn receiver(self) -> Self {
        match self {
            Self::Operand => Self::Plain,
            _ => self,
        }
    }

    fn child(self, data: &Data<'_>, child: Id) -> Self {
        match data {
            Data::Assignment { value, .. } if *value == child => Self::Assigned,
            Data::Variable(variable) if variable.init == Some(child) => {
                Self::Result { switches: true }
            }
            Data::Assignment { .. } | Data::Variable(_) => Self::Plain,
            Data::ArrayAccess { index, .. } if *index == child => Self::Plain,
            _ => self,
        }
    }

    pub(super) const fn step(self, is_switch: bool, wrap: i32) -> i32 {
        match self {
            Self::Plain => 0,
            Self::Result { switches } if is_switch && !switches => 0,
            Self::Choice { depth, assigned } if is_switch => {
                if depth == 1 && assigned {
                    wrap
                } else {
                    0
                }
            }
            Self::Choice { depth, .. } => depth.saturating_mul(wrap),
            _ => wrap,
        }
    }

    pub(super) fn children(self, data: &Data<'_>, mut each: impl FnMut(Id, Self)) {
        let below = self.below(data);
        data.children(&mut |id| each(id, below.child(data, id)));
    }
}

#[derive(Debug)]
pub(super) enum Task {
    Statement(Id, Levels),
    Member(Id, Levels),
    Nested(Id, Rc<Parent>),
    Wrap(u32, u32, Id),
}

#[derive(Debug, Clone, Copy)]
struct Head {
    at: u32,
    column: i32,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(super) struct Checker<'a, 's> {
    pub file: &'a File<'s>,
    pub tasks: Vec<Task>,
    pub arguments: Vec<(u32, u32)>,
    constants: Vec<(u32, Option<u32>)>,
    pub by: Steps,
    heads: Vec<Head>,
    found: &'a mut Vec<Finding>,
    before: usize,
}

impl<'a, 's> Checker<'a, 's> {
    pub(super) fn new(file: &'a File<'s>, by: Steps, found: &'a mut Vec<Finding>) -> Self {
        let heads = (0..file.line_count())
            .map(|index| {
                let text = file.line_text(index);
                let blank = text.len() - text.trim_start().len();
                let at = u32::try_from(file.line_start(index) + blank).unwrap_or(u32::MAX);
                let column = i32::try_from(file.column(at)).unwrap_or(i32::MAX) - 1;
                Head { at, column }
            })
            .collect();
        Self {
            file,
            tasks: Vec::new(),
            arguments: arguments(file),
            constants: constants(file),
            by,
            heads,
            before: found.len(),
            found,
        }
    }

    pub(super) fn run(&mut self) {
        let Data::CompilationUnit {
            package,
            imports,
            types,
            ..
        } = self.file.data(self.file.root)
        else {
            return;
        };
        for id in package.iter().chain(imports) {
            if !matches!(
                self.file.data(*id),
                Data::Import {
                    is_static: true,
                    ..
                }
            ) {
                self.top_line(*id);
            }
        }
        let types: Vec<Id> = types.clone();
        self.members(&types, &Levels::one(0));
        self.tasks.reverse();
        while let Some(task) = self.tasks.pop() {
            let before = self.tasks.len();
            match task {
                Task::Statement(id, levels) => self.statement(id, &levels),
                Task::Member(id, levels) => self.member(id, &levels),
                Task::Nested(id, parent) => self.nested_node(id, &parent),
                Task::Wrap(start, end, id) => {
                    let skip = self.exclusions(id);
                    self.wrapped(start, end, &skip, self.by.wrap);
                }
            }
            if let Some(added) = self.tasks.get_mut(before..) {
                added.reverse();
            }
        }
        self.one_per_line();
    }

    fn one_per_line(&mut self) {
        let own = self.found.split_off(self.before);
        let mut lines = BTreeMap::new();
        for finding in own {
            _ = lines.entry(finding.line).or_insert(finding);
        }
        self.found.extend(lines.into_values());
    }

    pub(super) fn before_semicolon(&self, end: u32) -> u32 {
        self.file
            .previous(end)
            .filter(|token| token.kind == TokenKind::Semicolon)
            .map_or(end, |token| token.start)
    }

    fn top_line(&mut self, id: Id) {
        let end = self.before_semicolon(self.end(id));
        let mut start = self.start(id);
        if let Data::Package { annotations, .. } = self.file.data(id) {
            for id in annotations {
                self.annotation(*id, self.by.wrap);
                start = self
                    .file
                    .next(self.end(*id))
                    .map_or(start, |token| token.start);
            }
        }
        self.exact_first(start, &Levels::one(0));
        self.wrapped(start, end, &[], self.by.wrap);
    }

    pub(super) fn parent(&self, at: u32, levels: &Levels) -> Rc<Parent> {
        Rc::new(Parent {
            line: self.line(at),
            same: levels.clone(),
            call: levels.clone(),
            levels: levels.clone(),
            lambda: Levels::one(self.line_column(at) + self.by.wrap),
            extra: None,
            is_call: false,
        })
    }

    pub(super) fn constant_around(&self, at: u32) -> Option<u32> {
        let index = self.constants.partition_point(|(from, _)| *from <= at);
        self.constants.get(index.checked_sub(1)?)?.1
    }

    pub(super) fn start(&self, id: Id) -> u32 {
        self.file.ast[id].start
    }

    pub(super) fn end(&self, id: Id) -> u32 {
        self.file.ast[id].end
    }

    pub(super) fn line(&self, at: u32) -> usize {
        self.file.line_index(at)
    }

    pub(super) fn head_column(&self, line: usize) -> i32 {
        self.heads.get(line).map_or(0, |head| head.column)
    }

    pub(super) fn line_column(&self, at: u32) -> i32 {
        self.heads.get(self.line(at)).map_or(0, |head| head.column)
    }

    pub(super) fn column(&self, at: u32) -> i32 {
        i32::try_from(self.file.column(at)).unwrap_or(i32::MAX) - 1
    }

    pub(super) fn is_first(&self, at: u32) -> bool {
        self.heads
            .get(self.line(at))
            .is_some_and(|head| head.at == at)
    }

    pub(super) fn is_tabbed(&self, at: u32) -> bool {
        u32::try_from(self.file.line_start(self.file.line_index(at)))
            .is_ok_and(|start| self.file.text(start, at).contains('\t'))
    }

    pub(super) fn report(&mut self, at: u32, expected: &str) {
        let actual = self.line_column(at);
        let message = format!("Indent by {expected} columns instead of {actual}");
        self.found
            .push(self.file.finding("Indentation", at, message));
    }

    pub(super) fn exact(&mut self, at: u32, levels: &Levels) {
        if !levels.has(self.line_column(at)) {
            self.report(at, &levels.describe());
        }
    }

    pub(super) fn exact_first(&mut self, at: u32, levels: &Levels) {
        if self.is_first(at) {
            self.exact(at, levels);
        }
    }

    pub(super) fn fits(&self, column: i32, levels: &Levels) -> bool {
        if self.by.strict {
            levels.has(column)
        } else {
            column >= levels.min()
        }
    }

    pub(super) fn aligned(&mut self, at: u32, levels: &Levels) -> bool {
        let fits = !self.is_first(at) || self.fits(self.line_column(at), levels);
        if !fits {
            self.report(at, &levels.describe());
        }
        fits
    }

    pub(super) fn at_least(&mut self, at: u32, level: i32) {
        if self.is_first(at) && self.line_column(at) < level {
            self.report(at, &format!("at least {level}"));
        }
    }

    pub(super) fn first_tokens(&self, start: u32, end: u32) -> Vec<Token> {
        let mut line = self.line(start);
        let mut all = Vec::new();
        let last = self.line(end.saturating_sub(1).max(start));
        while line < last {
            line += 1;
            let begin = u32::try_from(self.file.line_start(line)).unwrap_or(u32::MAX);
            let index = self.file.token_index(begin);
            if let Some(quotes) = self.quotes(index, begin)
                && quotes.start < end
            {
                line = self.line(quotes.start);
                all.push(quotes);
                continue;
            }
            if let Some(token) = self.file.lexed.tokens.get(index)
                && token.start < end
            {
                line = self.line(token.start);
                all.push(*token);
            }
        }
        all
    }

    fn quotes(&self, index: usize, begin: u32) -> Option<Token> {
        let token = self.file.lexed.tokens.get(index.checked_sub(1)?)?;
        let is_open = token.kind == TokenKind::TextBlock && token.end > begin;
        is_open.then(|| Token {
            start: token.end - 3,
            ..*token
        })
    }

    pub(super) fn wrapped(&mut self, start: u32, end: u32, skip: &[(u32, u32)], step: i32) {
        self.wrapped_from(self.line_column(start), start, end, skip, step);
    }

    pub(super) fn wrapped_from(
        &mut self,
        base: i32,
        start: u32,
        end: u32,
        skip: &[(u32, u32)],
        step: i32,
    ) {
        let tokens = self.first_tokens(start, end);
        self.wrapped_tokens(base, &tokens, skip, step);
    }

    pub(super) fn wrapped_tokens(
        &mut self,
        base: i32,
        tokens: &[Token],
        skip: &[(u32, u32)],
        step: i32,
    ) {
        for token in tokens {
            if is_skipped(skip, token.start) || self.is_ending(token) {
                continue;
            }
            let closes = matches!(token.kind, TokenKind::RightParen);
            let level = if closes { base } else { base + step };
            let column = self.column(token.start);
            if column < level {
                self.report(token.start, &format!("at least {level}"));
            } else if self.by.strict && column != level {
                self.report(token.start, &level.to_string());
            }
        }
    }

    fn is_ending(&self, token: &Token) -> bool {
        token.kind == TokenKind::TextBlock && !self.is_first(token.start)
    }

    pub(super) fn is_reference_to_new(&self, token: &Token) -> bool {
        let before = self.file.previous(token.start).map(|token| token.kind);
        token.kind == TokenKind::Keyword(Keyword::New) && before == Some(TokenKind::DoubleColon)
    }

    pub(super) fn token_in(&self, start: u32, end: u32, kind: TokenKind) -> Option<u32> {
        self.file
            .tokens(start, end)
            .iter()
            .find(|token| token.kind == kind)
            .map(|token| token.start)
    }

    pub(super) fn left_brace(&self, id: Id) -> Option<u32> {
        self.file.body_start(id)
    }

    pub(super) fn right_brace(&self, id: Id) -> Option<u32> {
        let end = self.end(id);
        self.file
            .previous(end)
            .filter(|token| token.kind == TokenKind::RightBrace)
            .map(|token| token.start)
    }

    pub(super) fn close_paren(&mut self, open: u32, close: u32, levels: &Levels) {
        self.exact_first(open, levels);
        if self.is_first(close) {
            let levels = levels.clone().with(self.column(open) + 1);
            self.exact(close, &levels);
        }
    }

    pub(super) fn matching(&self, open: u32, end: u32) -> Option<u32> {
        let mut depth = 0_usize;
        for token in self.file.tokens(open, end) {
            match token.kind {
                TokenKind::LeftParen => depth += 1,
                TokenKind::RightParen => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(token.start);
                    }
                }
                _ => {}
            }
        }
        None
    }
}

pub(super) fn is_skipped(skip: &[(u32, u32)], at: u32) -> bool {
    let index = skip.partition_point(|(start, _)| *start <= at);
    let before = index.checked_sub(1).and_then(|index| skip.get(index));
    before.is_some_and(|(_, end)| at < *end)
}

pub(super) fn merged(mut ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    ranges.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start < last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

fn arguments(file: &File<'_>) -> Vec<(u32, u32)> {
    let mut spans = Vec::new();
    file.ast.walk(file.root, &mut |id, _| {
        if let Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } = file.data(id)
            && let (Some(first), Some(last)) = (args.first(), args.last())
        {
            spans.push((file.ast[*first].start, file.ast[*last].end));
        }
        true
    });
    merged(spans)
}

fn constants(file: &File<'_>) -> Vec<(u32, Option<u32>)> {
    let mut parts = Vec::new();
    let mut open: Vec<(u32, u32)> = Vec::new();
    let leave = |open: &mut Vec<(u32, u32)>, parts: &mut Vec<_>, at: u32| {
        while let Some((_, end)) = open.pop_if(|(_, end)| *end <= at) {
            parts.push((end, open.last().map(|(start, _)| *start)));
        }
    };
    file.ast.walk(file.root, &mut |id, _| {
        let node = &file.ast[id];
        if matches!(&node.data, Data::Variable(variable) if variable.enum_constant) {
            leave(&mut open, &mut parts, node.start);
            open.push((node.start, node.end));
            parts.push((node.start, Some(node.start)));
        }
        true
    });
    leave(&mut open, &mut parts, u32::MAX);
    parts
}
