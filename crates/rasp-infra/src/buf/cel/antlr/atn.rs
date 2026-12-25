/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use std::collections::HashSet;
use std::sync::OnceLock;

use super::contexts::{Contexts, EMPTY, EMPTY_STATE, NONE};
use super::intervals::Intervals;
use super::table::SERIALIZED;
use super::{EOF, EPSILON};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Basic,
    RuleStart,
    BlockStart,
    PlusBlockStart,
    StarBlockStart,
    RuleStop,
    BlockEnd,
    StarLoopBack,
    StarLoopEntry,
    PlusLoopBack,
    LoopEnd,
}

#[derive(Debug, Clone)]
pub(super) enum Edge {
    Epsilon {
        target: usize,
        outermost: Option<usize>,
    },
    Range {
        target: usize,
        low: i32,
        high: i32,
    },
    Rule {
        target: usize,
        follow: usize,
    },
    Precedence {
        target: usize,
        level: u8,
    },
    Set {
        target: usize,
        set: Intervals,
    },
}

impl Edge {
    pub(super) fn target(&self) -> usize {
        match self {
            Self::Epsilon { target, .. }
            | Self::Range { target, .. }
            | Self::Rule { target, .. }
            | Self::Precedence { target, .. }
            | Self::Set { target, .. } => *target,
        }
    }

    pub(super) fn is_epsilon(&self) -> bool {
        !matches!(self, Self::Range { .. } | Self::Set { .. })
    }

    pub(super) fn matches(&self, token: i32) -> bool {
        match self {
            Self::Range { low, high, .. } => token >= *low && token <= *high,
            Self::Set { set, .. } => set.contains(token),
            _ => false,
        }
    }
}

#[derive(Debug)]
pub(super) struct State {
    pub(super) kind: Kind,
    pub(super) rule: usize,
    pub(super) end: usize,
    pub(super) precedence: bool,
    pub(super) edges: Vec<Edge>,
    next: OnceLock<Intervals>,
}

impl State {
    pub(super) fn only_epsilon(&self) -> bool {
        self.edges.first().is_some_and(Edge::is_epsilon)
    }
}

#[derive(Debug, Default)]
pub(super) struct Atn {
    states: Vec<State>,
    decisions: Vec<usize>,
    stops: Vec<usize>,
}

struct Reader(std::slice::Iter<'static, u16>);

impl Reader {
    fn next(&mut self) -> Option<usize> {
        self.0.next().copied().map(usize::from)
    }

    fn int(&mut self) -> Option<i32> {
        self.0.next().copied().map(i32::from)
    }

    fn list(&mut self) -> Option<Vec<usize>> {
        let count = self.next()?;
        (0..count).map(|_| self.next()).collect()
    }
}

fn kind(value: usize) -> Option<Kind> {
    Some(match value {
        1 => Kind::Basic,
        2 => Kind::RuleStart,
        3 => Kind::BlockStart,
        4 => Kind::PlusBlockStart,
        5 => Kind::StarBlockStart,
        7 => Kind::RuleStop,
        8 => Kind::BlockEnd,
        9 => Kind::StarLoopBack,
        10 => Kind::StarLoopEntry,
        11 => Kind::PlusLoopBack,
        12 => Kind::LoopEnd,
        _ => return None,
    })
}

fn read_state(reader: &mut Reader) -> Option<State> {
    let kind = kind(reader.next()?)?;
    let rule = reader.next()?;
    let end = match kind {
        Kind::LoopEnd | Kind::BlockStart | Kind::PlusBlockStart | Kind::StarBlockStart => {
            reader.next()?
        }
        _ => 0,
    };
    Some(State {
        kind,
        rule,
        end,
        precedence: false,
        edges: Vec::new(),
        next: OnceLock::new(),
    })
}

fn read_sets(reader: &mut Reader) -> Option<Vec<Intervals>> {
    let count = reader.next()?;
    let mut sets = Vec::with_capacity(count);
    for _ in 0..count {
        let ranges = reader.next()?;
        let mut set = Intervals::default();
        if reader.next()? != 0 {
            set.add_one(EOF);
        }
        for _ in 0..ranges {
            set.add_range(reader.int()?, reader.int()?);
        }
        sets.push(set);
    }
    Some(sets)
}

fn read_edge(reader: &mut Reader, sets: &[Intervals]) -> Option<(usize, Edge, bool)> {
    let (source, target, kind) = (reader.next()?, reader.next()?, reader.next()?);
    let (first, second, third) = (reader.int()?, reader.int()?, reader.int()?);
    let low = if third == 0 { first } else { EOF };
    let mut outermost = false;
    let edge = match kind {
        1 | 6 => Edge::Epsilon {
            target,
            outermost: None,
        },
        2 => Edge::Range {
            target,
            low,
            high: second,
        },
        3 => {
            outermost = third == 0;
            Edge::Rule {
                target: usize::try_from(first).ok()?,
                follow: target,
            }
        }
        5 => Edge::Range {
            target,
            low,
            high: low,
        },
        7 => Edge::Set {
            target,
            set: sets.get(usize::try_from(first).ok()?)?.clone(),
        },
        10 => Edge::Precedence {
            target,
            level: u8::try_from(first).ok()?,
        },
        _ => return None,
    };
    Some((source, edge, outermost))
}

struct Return {
    rule: usize,
    follow: usize,
    outermost: bool,
}

impl Atn {
    pub(super) fn shared() -> &'static Self {
        static ATN: OnceLock<Atn> = OnceLock::new();
        ATN.get_or_init(|| Self::read(&mut Reader(SERIALIZED.iter())).unwrap_or_default())
    }

    fn read(reader: &mut Reader) -> Option<Self> {
        let (_version, _grammar, _tokens) = (reader.next()?, reader.next()?, reader.next()?);
        let count = reader.next()?;
        let states: Option<Vec<State>> = (0..count).map(|_| read_state(reader)).collect();
        let mut atn = Self {
            states: states?,
            decisions: Vec::new(),
            stops: Vec::new(),
        };
        let _non_greedy = reader.list()?;
        let recursive = reader.list()?;
        let starts = reader.list()?;
        let _modes = reader.list()?;
        for rule in 0..starts.len() {
            let stop = atn
                .states
                .iter()
                .position(|state| state.kind == Kind::RuleStop && state.rule == rule);
            atn.stops.push(stop?);
        }
        let sets = read_sets(reader)?;
        let recursive: HashSet<usize> = recursive
            .iter()
            .filter_map(|state| atn.state(*state))
            .map(|state| state.rule)
            .collect();
        atn.read_edges(reader, &sets, &recursive)?;
        atn.decisions = reader.list()?;
        atn.mark_precedence(&recursive);
        Some(atn)
    }

    fn read_edges(
        &mut self,
        reader: &mut Reader,
        sets: &[Intervals],
        recursive: &HashSet<usize>,
    ) -> Option<()> {
        let mut outermost: HashSet<(usize, usize)> = HashSet::new();
        for _ in 0..reader.next()? {
            let (source, edge, outer) = read_edge(reader, sets)?;
            let edges = &mut self.states.get_mut(source)?.edges;
            if outer {
                outermost.insert((source, edges.len()));
            }
            edges.push(edge);
        }
        let mut returns = Vec::new();
        for (number, state) in self.states.iter().enumerate() {
            for (index, edge) in state.edges.iter().enumerate() {
                let Edge::Rule { target, follow } = edge else {
                    continue;
                };
                let rule = self.state(*target)?.rule;
                let outer = outermost.contains(&(number, index)) && recursive.contains(&rule);
                returns.push(Return {
                    rule,
                    follow: *follow,
                    outermost: outer,
                });
            }
        }
        for Return {
            rule,
            follow,
            outermost,
        } in returns
        {
            let stop = *self.stops.get(rule)?;
            let outermost = outermost.then_some(rule);
            self.states.get_mut(stop)?.edges.push(Edge::Epsilon {
                target: follow,
                outermost,
            });
        }
        Some(())
    }

    fn mark_precedence(&mut self, recursive: &HashSet<usize>) {
        let marked: Vec<usize> = (0..self.states.len())
            .filter(|number| {
                self.is_precedence_loop(*number, recursive)
                    .unwrap_or_default()
            })
            .collect();
        for number in marked {
            if let Some(state) = self.states.get_mut(number) {
                state.precedence = true;
            }
        }
    }

    fn is_precedence_loop(&self, number: usize, recursive: &HashSet<usize>) -> Option<bool> {
        let state = self.state(number)?;
        if state.kind != Kind::StarLoopEntry || !recursive.contains(&state.rule) {
            return Some(false);
        }
        let end = self.state(state.edges.last()?.target())?;
        let after = self.state(end.edges.first()?.target())?;
        Some(end.kind == Kind::LoopEnd && end.only_epsilon() && after.kind == Kind::RuleStop)
    }

    pub(super) fn state(&self, number: usize) -> Option<&State> {
        self.states.get(number)
    }

    pub(super) fn decision(&self, decision: usize) -> usize {
        self.decisions.get(decision).copied().unwrap_or_default()
    }

    pub(super) fn stop(&self, rule: usize) -> usize {
        self.stops.get(rule).copied().unwrap_or_default()
    }

    pub(super) fn follow(&self, invoking: usize) -> Option<usize> {
        match self.state(invoking)?.edges.first()? {
            Edge::Rule { follow, .. } => Some(*follow),
            _ => None,
        }
    }

    pub(super) fn next_tokens(&self, state: usize) -> &Intervals {
        static NOTHING: OnceLock<Intervals> = OnceLock::new();
        match self.state(state) {
            Some(found) => found
                .next
                .get_or_init(|| self.look(state, NONE, &mut Contexts::default())),
            None => NOTHING.get_or_init(Intervals::default),
        }
    }

    pub(super) fn look(&self, state: usize, context: u32, contexts: &mut Contexts) -> Intervals {
        let mut look = Look {
            atn: self,
            contexts,
            busy: HashSet::new(),
            called: HashSet::new(),
            tokens: Intervals::default(),
        };
        look.visit(state, context);
        look.tokens
    }
}

struct Look<'a> {
    atn: &'a Atn,
    contexts: &'a mut Contexts,
    busy: HashSet<(usize, u32)>,
    called: HashSet<usize>,
    tokens: Intervals,
}

impl Look<'_> {
    fn visit(&mut self, number: usize, context: u32) {
        if !self.busy.insert((number, context)) {
            return;
        }
        let Some(state) = self.atn.state(number) else {
            return;
        };
        if state.kind == Kind::RuleStop {
            if context == NONE {
                self.tokens.add_one(EPSILON);
            } else if self.contexts.is_empty(context) {
                self.tokens.add_one(EOF);
            } else {
                self.leave(state.rule, context);
            }
            return;
        }
        for edge in &state.edges {
            match edge {
                Edge::Rule { target, follow } => self.enter(*target, *follow, context),
                Edge::Epsilon { target, .. } | Edge::Precedence { target, .. } => {
                    self.visit(*target, context);
                }
                Edge::Range { low, high, .. } => self.tokens.add_range(*low, *high),
                Edge::Set { set, .. } => self.tokens.add_all(set),
            }
        }
    }

    fn leave(&mut self, rule: usize, context: u32) {
        let removed = self.called.remove(&rule);
        for link in self.contexts.links(context) {
            if link.state != EMPTY_STATE {
                self.visit(
                    usize::try_from(link.state).unwrap_or(usize::MAX),
                    link.parent,
                );
            }
        }
        if removed {
            self.called.insert(rule);
        }
    }

    fn enter(&mut self, target: usize, follow: usize, context: u32) {
        let Some(rule) = self.atn.state(target).map(|state| state.rule) else {
            return;
        };
        if self.called.contains(&rule) {
            return;
        }
        let follow = u32::try_from(follow).unwrap_or(EMPTY_STATE);
        let once = self.contexts.single(context, follow);
        let twice = self.contexts.single(once, follow);
        self.called.insert(rule);
        self.visit(target, twice);
        self.called.remove(&rule);
    }
}

pub(super) fn context_of(atn: &Atn, invoking: &[usize], contexts: &mut Contexts) -> u32 {
    let mut context = EMPTY;
    for state in invoking {
        let Some(follow) = atn.follow(*state) else {
            continue;
        };
        context = contexts.single(context, u32::try_from(follow).unwrap_or(EMPTY_STATE));
    }
    context
}
