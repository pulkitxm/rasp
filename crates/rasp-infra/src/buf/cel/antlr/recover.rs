/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::atn::Kind;
use super::intervals::{Intervals, literal};
use super::predict::{NoViable, Predictor};
use super::{EOF, EPSILON};

const MAX_DEPTH: usize = 250;
const MAX_ATTEMPTS: usize = 30;
const MAX_LOOKAHEAD: usize = 256;

#[derive(Debug, Clone)]
pub(in super::super) struct Token {
    pub(in super::super) kind: i32,
    pub(in super::super) at: usize,
    pub(in super::super) text: Rc<str>,
}

#[derive(Debug, Clone)]
pub(in super::super) struct Syntax {
    pub(in super::super) at: usize,
    pub(in super::super) message: String,
}

pub(in super::super) trait Input {
    fn index(&self) -> usize;
    fn seek(&mut self, index: usize);
    fn kind(&mut self) -> i32;
    fn second(&mut self) -> i32;
    fn consume(&mut self);
    fn current(&mut self) -> Token;
    fn previous(&self) -> Option<Token>;
    fn token(&self, index: usize) -> Token;
    fn text(&self, start: usize, stop: usize) -> String;
    fn report(&mut self, error: Syntax) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Stop {
    Recursion,
    Lookahead,
    Attempts,
    TooMany,
}

impl Stop {
    pub(in super::super) fn message(self) -> Option<String> {
        match self {
            Self::Recursion => Some(format!("expression recursion limit exceeded: {MAX_DEPTH}")),
            Self::Lookahead => Some(format!(
                "error recovery token lookahead limit exceeded: {MAX_LOOKAHEAD}"
            )),
            Self::Attempts | Self::TooMany => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Failure {
    Rule,
    Whole(Stop),
}

impl From<Stop> for Failure {
    fn from(stop: Stop) -> Self {
        Self::Whole(stop)
    }
}

#[derive(Debug)]
enum Problem {
    NoViable(NoViable),
    Mismatch { token: Token, expected: String },
}

#[derive(Debug)]
pub(in super::super) struct Recognizer<'a, I> {
    pub(in super::super) input: I,
    predictor: &'a mut Predictor,
    state: usize,
    levels: Vec<u8>,
    invoking: Vec<usize>,
    depths: HashMap<usize, usize>,
    problem: Option<Problem>,
    recovering: bool,
    last_index: Option<usize>,
    last_states: HashSet<usize>,
    attempts: usize,
}

fn quote(text: &str) -> String {
    let text = text
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("'{text}'")
}

impl<'a, I: Input> Recognizer<'a, I> {
    pub(in super::super) fn new(input: I, predictor: &'a mut Predictor) -> Self {
        Self {
            input,
            predictor,
            state: usize::MAX,
            levels: vec![0],
            invoking: Vec::new(),
            depths: HashMap::new(),
            problem: None,
            recovering: false,
            last_index: None,
            last_states: HashSet::new(),
            attempts: 0,
        }
    }

    pub(in super::super) fn at(&mut self, state: usize) {
        self.state = state;
    }

    pub(in super::super) fn enter(&mut self, state: usize, rule: usize) -> Result<(), Stop> {
        self.invoking.push(self.state);
        self.state = state;
        let depth = self.depths.entry(rule).or_default();
        *depth += 1;
        if self.predictor.is_spent() {
            return Err(Stop::Attempts);
        }
        if *depth > MAX_DEPTH {
            Err(Stop::Recursion)
        } else {
            Ok(())
        }
    }

    pub(in super::super) fn leave(&mut self, rule: usize) {
        if let Some(depth) = self.depths.get_mut(&rule) {
            *depth = depth.saturating_sub(1);
        }
        if let Some(state) = self.invoking.pop() {
            self.state = state;
        }
    }

    pub(in super::super) fn push_level(&mut self, level: u8) {
        self.levels.push(level);
    }

    pub(in super::super) fn pop_level(&mut self) {
        self.levels.pop();
    }

    fn outer(&self) -> &[usize] {
        self.invoking.get(1..).unwrap_or_default()
    }

    pub(in super::super) fn predict(&mut self, decision: usize) -> Result<usize, Failure> {
        let level = self.levels.last().copied().unwrap_or_default();
        let outer = self.invoking.get(1..).unwrap_or_default();
        match self
            .predictor
            .predict(&mut self.input, decision, level, outer)
        {
            Ok(alt) => {
                self.problem = None;
                Ok(alt)
            }
            Err(failure) => {
                self.problem = Some(Problem::NoViable(failure));
                Err(Failure::Rule)
            }
        }
    }

    pub(in super::super) fn no_viable(&mut self) -> Failure {
        let index = self.input.index();
        self.problem = Some(Problem::NoViable(NoViable {
            start: index,
            offending: index,
        }));
        Failure::Rule
    }

    fn check(&self) -> Result<(), Failure> {
        if self.problem.is_some() {
            Err(Failure::Rule)
        } else {
            Ok(())
        }
    }

    fn notify(&mut self, at: usize, message: String) -> Result<(), Stop> {
        if self.input.report(Syntax { at, message }) {
            Ok(())
        } else {
            Err(Stop::TooMany)
        }
    }

    fn matched(&mut self) {
        self.recovering = false;
        self.last_states.clear();
        self.last_index = None;
    }

    fn consume(&mut self) {
        if self.input.kind() != EOF {
            self.input.consume();
        }
    }

    pub(in super::super) fn expect(&mut self, kind: i32) -> Result<Token, Failure> {
        self.expect_any(|found| found == kind)?.ok_or(Failure::Rule)
    }

    pub(in super::super) fn expect_any(
        &mut self,
        accept: impl Fn(i32) -> bool,
    ) -> Result<Option<Token>, Stop> {
        if accept(self.input.kind()) {
            let token = self.input.current();
            self.matched();
            self.consume();
            return Ok(Some(token));
        }
        self.recover_inline()
    }

    fn recover_inline(&mut self) -> Result<Option<Token>, Stop> {
        self.count_attempt()?;
        if let Some(token) = self.delete_token()? {
            self.consume();
            return Ok(Some(token));
        }
        if self.insert_token()? {
            return Ok(Some(self.missing()));
        }
        self.mismatch();
        Ok(None)
    }

    fn count_attempt(&mut self) -> Result<(), Stop> {
        if self.attempts == MAX_ATTEMPTS {
            let at = self.input.current().at;
            self.notify(
                at,
                format!("error recovery attempt limit exceeded: {MAX_ATTEMPTS}"),
            )?;
            return Err(Stop::Attempts);
        }
        self.attempts += 1;
        Ok(())
    }

    fn mismatch(&mut self) {
        let token = self.input.current();
        self.problem = Some(Problem::Mismatch {
            token,
            expected: self.expected().describe(),
        });
    }

    fn missing(&mut self) -> Token {
        let kind = self.expected().first();
        let text = if kind == EOF {
            "<missing EOF>".to_owned()
        } else {
            format!("<missing {}>", literal(kind).unwrap_or("undefined"))
        };
        let current = self.input.current();
        let near = if current.kind == EOF {
            self.input.previous()
        } else {
            None
        };
        Token {
            kind,
            at: near.unwrap_or(current).at,
            text: text.into(),
        }
    }

    fn insert_token(&mut self) -> Result<bool, Stop> {
        let kind = self.input.kind();
        let edge = self
            .predictor
            .atn
            .state(self.state)
            .and_then(|state| state.edges.first());
        let Some(next) = edge.map(super::atn::Edge::target) else {
            return Ok(false);
        };
        let outer = self.invoking.get(1..).unwrap_or_default();
        if !self.predictor.look(next, outer).contains(kind) {
            return Ok(false);
        }
        if !self.recovering {
            self.recovering = true;
            let token = self.input.current();
            let expected = self.expected().describe();
            let message = format!("missing {expected} at {}", quote(&token.text));
            self.notify(token.at, message)?;
        }
        Ok(true)
    }

    fn delete_token(&mut self) -> Result<Option<Token>, Stop> {
        let next = self.input.second();
        if !self.expected().contains(next) {
            return Ok(None);
        }
        self.report_unwanted()?;
        self.consume();
        let token = self.input.current();
        self.matched();
        Ok(Some(token))
    }

    fn report_unwanted(&mut self) -> Result<(), Stop> {
        if self.recovering {
            return Ok(());
        }
        self.recovering = true;
        let token = self.input.current();
        let expected = self.expected().describe();
        let message = format!(
            "extraneous input {} expecting {expected}",
            quote(&token.text)
        );
        self.notify(token.at, message)
    }

    fn expected(&self) -> Intervals {
        let atn = self.predictor.atn;
        let mut following = atn.next_tokens(self.state);
        let mut expected = following.clone();
        if !following.contains(EPSILON) {
            return expected;
        }
        expected.remove_one(EPSILON);
        for state in self.outer().iter().rev() {
            if !following.contains(EPSILON) {
                break;
            }
            let Some(follow) = atn.follow(*state) else {
                break;
            };
            following = atn.next_tokens(follow);
            expected.add_all(following);
            expected.remove_one(EPSILON);
        }
        if following.contains(EPSILON) {
            expected.add_one(EOF);
        }
        expected
    }

    fn recovery_set(&self) -> Intervals {
        let atn = self.predictor.atn;
        let mut set = Intervals::default();
        for state in self.outer().iter().rev() {
            if let Some(follow) = atn.follow(*state) {
                set.add_all(atn.next_tokens(follow));
            }
        }
        set.remove_one(EPSILON);
        set
    }

    pub(in super::super) fn sync(&mut self) -> Result<(), Failure> {
        self.sync_only()?;
        self.check()
    }

    pub(in super::super) fn sync_only(&mut self) -> Result<(), Stop> {
        if self.recovering {
            return Ok(());
        }
        let kind = self.input.kind();
        let next = self.predictor.atn.next_tokens(self.state);
        if next.contains(EPSILON) || next.contains(kind) {
            return Ok(());
        }
        match self.predictor.atn.state(self.state).map(|state| state.kind) {
            Some(
                Kind::BlockStart
                | Kind::StarBlockStart
                | Kind::PlusBlockStart
                | Kind::StarLoopEntry,
            ) => {
                if self.delete_token()?.is_none() {
                    self.mismatch();
                }
            }
            Some(Kind::PlusLoopBack | Kind::StarLoopBack) => {
                self.report_unwanted()?;
                let mut follow = self.expected();
                follow.add_all(&self.recovery_set());
                while self.input.kind() != EOF && !follow.contains(self.input.kind()) {
                    self.consume();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(in super::super) fn settle(&mut self) -> Result<(), Stop> {
        let Some(problem) = self.problem.take() else {
            return Ok(());
        };
        self.report(problem)?;
        self.recover()
    }

    fn report(&mut self, problem: Problem) -> Result<(), Stop> {
        if self.recovering {
            return Ok(());
        }
        self.recovering = true;
        match problem {
            Problem::Mismatch { token, expected } => {
                let text = quote(&token.text);
                self.notify(
                    token.at,
                    format!("mismatched input {text} expecting {expected}"),
                )
            }
            Problem::NoViable(NoViable { start, offending }) => {
                let text = if self.input.token(start).kind == EOF {
                    "<EOF>".to_owned()
                } else {
                    self.input.text(start, offending)
                };
                let at = self.input.token(offending).at;
                self.notify(
                    at,
                    format!("no viable alternative at input {}", quote(&text)),
                )
            }
        }
    }

    fn recover(&mut self) -> Result<(), Stop> {
        self.count_attempt()?;
        let mut ahead = 0;
        let index = self.input.index();
        if self.last_index == Some(index) && self.last_states.contains(&self.state) {
            ahead += 1;
            self.consume();
        }
        self.last_index = Some(self.input.index());
        self.last_states.insert(self.state);
        let follow = self.recovery_set();
        while self.input.kind() != EOF && !follow.contains(self.input.kind()) {
            if ahead >= MAX_LOOKAHEAD {
                return Err(Stop::Lookahead);
            }
            ahead += 1;
            self.consume();
        }
        Ok(())
    }
}
