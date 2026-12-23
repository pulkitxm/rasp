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
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Verb {
    Create,
    Declare,
    #[default]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Block,
    Value,
    Repeat,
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
    verb: Verb,
    handles: bool,
    brackets: usize,
    place: Place,
    end: Option<(End, usize)>,
    problem: Option<(usize, String)>,
}

impl Blocks {
    pub(super) fn take(&mut self, token: &Token<'_>) {
        if !self.is_on {
            return;
        }
        match token.text.strip_prefix(':') {
            Some(word) if !word.is_empty() && self.routine.statement == Statement::Routine => {
                self.routine.place = Place::Edge;
                self.routine.take(&Token {
                    kind: Kind::Word,
                    text: word,
                    ..*token
                });
            }
            _ => self.routine.take(token),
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
        let is_sure =
            |(block, _): &&(Block, usize)| !matches!(block, Block::If | Block::CaseOfValue);
        let unclosed = routine.open.iter().rev().find(is_sure).map(unclosed);
        self.problem = self.problem.take().or(routine.problem).or(unclosed);
    }
}

fn unclosed((block, start): &(Block, usize)) -> (usize, String) {
    let name = match block {
        Block::Begin => "a BEGIN",
        Block::Case | Block::CaseOfValue => "a CASE",
        Block::For => "a FOR",
        Block::If => "an IF",
        Block::Loop => "a LOOP",
        Block::Repeat => "a REPEAT",
        Block::While => "a WHILE",
    };
    (*start, format!("has {name} without its END"))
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
                    self.report_stray(token.start);
                }
                if NAMED.iter().any(|(word, _)| is(word)) {
                    self.statement = Statement::Routine;
                    self.place = Place::Edge;
                    self.take_in_routine(token, &is);
                    return;
                }
                if is("create") || is("alter") {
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

    fn report_stray(&mut self, start: usize) {
        let found = Some((start, "has an END that closes nothing".to_owned()));
        self.problem = self.problem.take().or(found);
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
        if is_at_an_edge {
            self.verb = if is("create") {
                Verb::Create
            } else if is("declare") {
                Verb::Declare
            } else {
                Verb::Other
            };
        }
        match token.text {
            "(" => self.brackets += 1,
            ")" => self.brackets = self.brackets.saturating_sub(1),
            ";" => {
                self.brackets = 0;
                self.handles = false;
                self.verb = Verb::Other;
                if let Some((block @ Block::CaseOfValue, _)) = self.open.last_mut() {
                    *block = Block::Case;
                }
            }
            _ => {}
        }
        if self.verb == Verb::Create {
            if ROUTINES.iter().any(|routine| is(routine)) {
                self.has_opened = false;
                self.verb = Verb::Other;
            } else if token.text == "(" || OBJECTS.iter().any(|object| is(object)) {
                self.verb = Verb::Other;
            }
        }
        let is_outside = self.brackets == 0;
        if is("end") {
            let ends_a_value = self.top() == Some(Block::CaseOfValue) && place != Place::Name;
            let end = if ends_a_value {
                End::Value
            } else if is_at_an_edge || place == Place::Closed {
                End::Block
            } else {
                End::Repeat
            };
            self.end = Some((end, token.start));
            return;
        }
        self.handles |= self.verb == Verb::Declare && is("handler");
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
            || (is("do") && !is_at_an_edge)
            || is("row")
            || is("atomic");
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
        let Some((end, start)) = self.end.take() else {
            return false;
        };
        if end == End::Value {
            _ = self.open.pop();
            return next("case");
        }
        let named = NAMED.into_iter().find(|(word, _)| next(word));
        let block = named.map_or(Block::Begin, |(_, block)| block);
        if end == End::Repeat && block != Block::Repeat {
            return false;
        }
        match self.open.last() {
            Some((top, _)) if *top == block => {
                _ = self.open.pop();
            }
            _ if block == Block::If => {}
            Some(open) if named.is_none() || self.open.iter().any(|(open, _)| *open == block) => {
                let found = unclosed(open);
                self.problem = self.problem.take().or(Some(found));
            }
            _ if self.has_opened || block == Block::Begin => self.report_stray(start),
            _ => {}
        }
        if named.is_none() {
            self.place = Place::Closed;
        }
        named.is_some()
    }
}
