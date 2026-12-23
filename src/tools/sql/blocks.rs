use std::ops::Range;

use super::lexer::{Kind, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Begin,
    Case,
    CaseOfValue,
    For,
    If,
    Loop,
    Repeat,
    While,
}

const NAMED: [(&str, Block); 6] = [
    ("case", Block::Case),
    ("for", Block::For),
    ("if", Block::If),
    ("loop", Block::Loop),
    ("repeat", Block::Repeat),
    ("while", Block::While),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Statement {
    #[default]
    Next,
    Begin,
    Create,
    Routine,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Place {
    #[default]
    Code,
    Edge,
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct End {
    start: usize,
    is_at_an_edge: bool,
}

pub(super) const ROUTINES: &[&str] = &["procedure", "function", "trigger", "event"];

const OBJECTS: &[&str] = &[
    "table",
    "view",
    "index",
    "database",
    "schema",
    "user",
    "role",
    "server",
    "tablespace",
];

const BEFORE_A_NAME: &[&str] = &[
    "and", "by", "case", "else", "not", "on", "or", "select", "set", "then", "when", "where",
];

#[derive(Debug, Default)]
pub(super) struct Blocks {
    pub(super) is_on: bool,
    pub(super) routines: Vec<Range<usize>>,
    pub(super) problem: Option<(usize, String)>,
    routine: Routine,
}

#[derive(Debug, Default)]
struct Routine {
    statement: Statement,
    start: usize,
    open: Vec<(Block, usize)>,
    has_opened: bool,
    handles: bool,
    brackets: usize,
    place: Place,
    end: Option<End>,
    stray: Option<usize>,
}

impl Blocks {
    pub(super) fn take(&mut self, token: &Token<'_>) {
        if self.is_on {
            self.routine.take(token);
        }
    }

    pub(super) fn finish(&mut self, end: usize) {
        let mut routine = std::mem::take(&mut self.routine);
        if !self.is_on {
            return;
        }
        _ = routine.close(&|_| false);
        if routine.statement == Statement::Routine {
            self.routines.push(routine.start..end);
        }
        let unclosed = routine.open.iter().rev().find_map(|(block, start)| {
            let name = match block {
                Block::Begin => "BEGIN",
                Block::Case => "CASE",
                Block::For => "FOR",
                Block::Loop => "LOOP",
                Block::Repeat => "REPEAT",
                Block::While => "WHILE",
                Block::CaseOfValue | Block::If => return None,
            };
            Some((*start, format!("has a {name} without its END")))
        });
        let stray = routine
            .stray
            .map(|start| (start, "has an END that closes nothing".to_owned()));
        self.problem = self.problem.take().or(stray).or(unclosed);
    }
}

impl Routine {
    fn take(&mut self, token: &Token<'_>) {
        let is = |word: &str| {
            token.kind == Kind::Word && !token.member && token.text.eq_ignore_ascii_case(word)
        };
        let is_one_of = |words: &[&str]| words.iter().any(|word| is(word));
        self.statement = match self.statement {
            Statement::Next => {
                self.start = token.start;
                if is("end") {
                    self.stray = self.stray.or(Some(token.start));
                }
                if is("create") {
                    Statement::Create
                } else if is("begin") {
                    Statement::Begin
                } else {
                    Statement::Other
                }
            }
            Statement::Begin if is("not") => {
                self.open(Block::Begin, self.start);
                Statement::Routine
            }
            Statement::Create if is_one_of(ROUTINES) => Statement::Routine,
            Statement::Create if !is_one_of(OBJECTS) => Statement::Create,
            Statement::Routine => {
                self.take_in_routine(token, &is);
                return;
            }
            Statement::Begin | Statement::Create | Statement::Other => Statement::Other,
        };
        if token.text == ";" {
            self.statement = Statement::Next;
        }
    }

    fn open(&mut self, block: Block, start: usize) {
        self.open.push((block, start));
        self.has_opened = true;
    }

    fn top(&self) -> Option<Block> {
        self.open.last().map(|(block, _)| *block)
    }

    fn take_in_routine(&mut self, token: &Token<'_>, is: &dyn Fn(&str) -> bool) {
        if self.close(is) {
            self.place = Place::Code;
            return;
        }
        let place = std::mem::take(&mut self.place);
        let is_at_an_edge = place == Place::Edge;
        match token.text {
            "(" => self.brackets += 1,
            ")" => self.brackets = self.brackets.saturating_sub(1),
            ";" => {
                self.brackets = 0;
                self.handles = false;
                if let Some((block @ Block::CaseOfValue, _)) = self.open.last_mut() {
                    *block = Block::Case;
                }
            }
            _ => {}
        }
        if is("create") && is_at_an_edge && self.open.is_empty() {
            self.has_opened = false;
        }
        let is_outside = self.brackets == 0;
        if is("end") {
            let ends_a_value = self.top() == Some(Block::CaseOfValue) && place != Place::Name;
            let may_end_a_repeat = self.top() == Some(Block::Repeat) && is_outside;
            if is_at_an_edge || ends_a_value || may_end_a_repeat {
                self.end = Some(End {
                    start: token.start,
                    is_at_an_edge,
                });
            }
            return;
        }
        self.handles |= is("handler");
        let may_begin = is_at_an_edge || self.handles || (!self.has_opened && place != Place::Name);
        let opened = if is("begin") && is_outside && may_begin {
            self.handles = false;
            Some(Block::Begin)
        } else if is("case") && !is_at_an_edge {
            Some(Block::CaseOfValue)
        } else {
            let reserved = [("loop", Block::Loop), ("while", Block::While)];
            let known: &[_] = if is_at_an_edge { &NAMED } else { &reserved };
            let known = known.iter().filter(|_| is_outside);
            known
                .copied()
                .find_map(|(word, block)| is(word).then_some(block))
        };
        if let Some(block) = opened {
            self.open(block, token.start);
        }
        let is_in_a_value = self.top() == Some(Block::CaseOfValue);
        let is_edge = matches!(token.text, ";" | ":")
            || matches!(opened, Some(Block::Begin | Block::Loop | Block::Repeat))
            || (!is_in_a_value && (is("then") || is("else")))
            || ["do", "row", "atomic"].into_iter().any(is);
        let is_before_a_name = BEFORE_A_NAME.iter().any(|word| is(word))
            || (token.kind == Kind::Symbol
                && token
                    .text
                    .ends_with(['(', ',', '=', '<', '>', '+', '-', '*', '/', '%']));
        self.place = if is_edge {
            Place::Edge
        } else if is_before_a_name {
            Place::Name
        } else {
            Place::Code
        };
    }

    fn close(&mut self, next: &dyn Fn(&str) -> bool) -> bool {
        let Some(end) = self.end.take() else {
            return false;
        };
        let top = self.top();
        if top == Some(Block::CaseOfValue) {
            _ = self.open.pop();
            return next("case");
        }
        let named = NAMED.into_iter().find(|(word, _)| next(word));
        let block = named.map_or(Block::Begin, |(_, block)| block);
        if !end.is_at_an_edge && block != Block::Repeat {
            return false;
        }
        if top == Some(block) {
            _ = self.open.pop();
        } else if block != Block::If && (self.has_opened || block == Block::Begin) {
            self.stray = self.stray.or(Some(end.start));
        }
        named.is_some()
    }
}
