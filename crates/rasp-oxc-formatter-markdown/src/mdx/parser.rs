use std::collections::BTreeMap;

use super::ahead::Ahead;
use super::ast::{Kind, NO_OFFSET, Node, Point, Position};

pub const MAX_DEPTH: usize = 1100;

pub struct Parser<'s> {
    pub source: &'s str,
    line_starts: Vec<usize>,
    pub offsets: BTreeMap<usize, usize>,
    pub in_block: bool,
    pub in_link: bool,
    pub at_start: bool,
    pub text_only: bool,
    pub depth: usize,
    pub failure: Option<&'static str>,
}

pub struct Eater<'v> {
    pub value: &'v str,
    pub line: usize,
    pub column: usize,
    pub ahead: Ahead<'v>,
}

impl<'v> Eater<'v> {
    pub fn new(value: &'v str, line: usize, column: usize) -> Self {
        Self { value, line, column, ahead: Ahead::new(value) }
    }
}

impl<'s> Parser<'s> {
    pub fn new(source: &'s str) -> Self {
        let line_starts = std::iter::once(0)
            .chain(memchr::memchr_iter(b'\n', source.as_bytes()).map(|at| at + 1))
            .collect();
        Self {
            source,
            line_starts,
            offsets: BTreeMap::new(),
            in_block: false,
            in_link: false,
            at_start: true,
            text_only: false,
            depth: 0,
            failure: None,
        }
    }

    pub fn parse(mut self) -> Result<Node, &'static str> {
        let start = Point { line: 1, column: 1, offset: 0 };
        let children = self.tokenize_block(self.source, start);
        if let Some(reason) = self.failure {
            return Err(reason);
        }
        let last = self.line_starts.len();
        let end = Point {
            line: last,
            column: self.source.len() - self.line_starts[last - 1] + 1,
            offset: self.source.len(),
        };
        Ok(Node::with(Kind::Root, Position { start, end }, children))
    }

    pub fn fail(&mut self, reason: &'static str) {
        self.failure.get_or_insert(reason);
    }

    pub fn point(&self, line: usize, column: usize) -> Point {
        let offset = self
            .line_starts
            .get(line - 1)
            .map(|start| start + column - 1)
            .filter(|offset| *offset <= self.source.len())
            .unwrap_or(NO_OFFSET);
        Point { line, column, offset }
    }

    pub fn now(&self, eater: &Eater<'_>) -> Point {
        self.point(eater.line, eater.column)
    }

    pub fn eater<'v>(&self, value: &'v str, at: Point) -> Eater<'v> {
        let mut eater = Eater::new(value, at.line, at.column);
        self.advance(&mut eater, "");
        eater
    }

    fn advance(&self, eater: &mut Eater<'_>, eaten: &str) {
        let newline = memchr::memrchr(b'\n', eaten.as_bytes());
        match newline {
            Some(last) => {
                eater.line += memchr::memchr_iter(b'\n', eaten.as_bytes()).count();
                eater.column = eaten.len() - last;
            }
            None => eater.column += eaten.len(),
        }
        if let Some(&offset) = self.offsets.get(&eater.line) {
            if newline.is_some() {
                eater.column += offset;
            } else if eater.column <= offset {
                eater.column = offset + 1;
            }
        }
    }

    pub fn eat(&mut self, eater: &mut Eater<'_>, len: usize) -> Position {
        let start = self.now(eater);
        let Some(eaten) = eater.value.get(..len) else {
            self.fail("a construct ends inside a character");
            eater.value = "";
            return Position { start, end: start };
        };
        eater.value = &eater.value[len..];
        self.advance(eater, eaten);
        Position { start, end: self.now(eater) }
    }

    pub fn eat_str(&mut self, eater: &mut Eater<'_>, eaten: &str) -> Position {
        if !eater.value.starts_with(eaten) {
            self.fail("a construct does not match its source");
            let at = self.now(eater);
            return Position { start: at, end: at };
        }
        self.eat(eater, eaten.len())
    }

    pub fn add_offset(&mut self, line: usize, amount: usize) {
        *self.offsets.entry(line).or_insert(0) += amount;
    }

    pub fn started(&mut self) {
        self.at_start = false;
    }

    pub fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.fail("it is nested too deeply");
        }
        self.failure.is_none()
    }

    pub fn leave(&mut self) {
        self.depth -= 1;
    }
}
