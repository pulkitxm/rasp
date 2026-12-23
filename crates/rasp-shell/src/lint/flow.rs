use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::directive::Analysis;
use super::numbers::Numbers;
use super::pages::Pages;
use super::tree::{Id, Tree};
use super::vars::leading_name;
use super::words::{
    assign_name, before_comment, brace_spans, compares, decoded, is_name, literal, param_name,
    unescape,
};
use crate::ast::{ArithmExpr, Assign, Command, DeclClause, FuncDecl, Loop, Word, WordPart};
use crate::lexer::is_number;
use crate::token::Token;
use crate::walk::Node;

pub(super) const EMPTY: u16 = 1;
pub(super) const CLEAN: u16 = 2;
pub(super) const DIRTY: u16 = 4;
const INTEGER: u16 = 8;
const NUMBER: u16 = 16;
const MAYBE_INTEGER: u16 = 32;
const READONLY: u16 = 64;
const MAYBE_KEPT: u16 = 128;
const VALUE: u16 = EMPTY | CLEAN | DIRTY;
const MAX_STEPS: usize = 6_000_000;
const MAX_STEPS_IN_CALLS: usize = 4_000_000;
const MOST_RESULTS: usize = 8;

const ALWAYS_NUMERIC: usize = 5;
pub(super) const NUMERIC: &[&str] = &[
    "#",
    "$",
    "!",
    "-",
    "?",
    "BASHPID",
    "BASH_ARGC",
    "BASH_LINENO",
    "BASH_MONOSECONDS",
    "BASH_SUBSHELL",
    "BASH_TRAPSIG",
    "COLUMNS",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "EUID",
    "FLAGS_ERROR",
    "FLAGS_FALSE",
    "FLAGS_TRUE",
    "HISTFILESIZE",
    "HISTSIZE",
    "LINENO",
    "LINES",
    "OPTIND",
    "PPID",
    "RANDOM",
    "READLINE_ARGUMENT",
    "READLINE_MARK",
    "READLINE_POINT",
    "SECONDS",
    "SHELLOPTS",
    "SHLVL",
    "SRANDOM",
    "UID",
];

#[derive(Clone, Default)]
struct State {
    live: bool,
    ended: bool,
    lost: bool,
    vars: Pages<u16>,
    locals: Pages<u16>,
    globals: Pages<u16>,
    funcs: Pages<u32>,
}

impl State {
    const fn is_open(&self) -> bool {
        self.live || self.lost && !self.ended
    }

    const fn is_closed(&self) -> bool {
        self.lost && self.ended
    }

    fn slot(&mut self, at: usize) -> &mut Pages<u16> {
        if self.locals.get(at).is_some() {
            &mut self.locals
        } else {
            &mut self.vars
        }
    }
}

#[derive(Clone, Default)]
struct Needs {
    scoped: BTreeMap<usize, u16>,
    shared: BTreeMap<usize, u16>,
    funcs: BTreeMap<usize, u32>,
}

impl Needs {
    fn len(&self) -> usize {
        self.scoped.len() + self.shared.len() + self.funcs.len()
    }
}

struct Frame {
    func: u32,
    outer: State,
    prefixed: BTreeMap<usize, u16>,
    needs: RefCell<Needs>,
    refused: Numbers,
    entered: Numbers,
    returned: Option<State>,
}

struct Seen {
    live: bool,
    needs: Needs,
    refused: Numbers,
    entered: Numbers,
    result: State,
}

pub(super) struct Flow<'a> {
    values: HashMap<Id, u16>,
    dead_values: HashMap<Id, u16>,
    reached: HashSet<Id>,
    skipped: HashSet<Id>,
    called: HashSet<Id>,
    integers: HashSet<Id>,
    pub(super) names: HashMap<&'a str, usize>,
}

struct Engine<'t, 'a> {
    tree: &'t Tree<'a>,
    names: HashMap<&'a str, usize>,
    initial: Vec<u16>,
    sets: Vec<Vec<Id>>,
    known_sets: HashMap<Vec<Id>, u32>,
    frames: Vec<Frame>,
    running: Numbers,
    left: Option<State>,
    memo: HashMap<u32, Vec<Seen>>,
    steps: usize,
    depth: u32,
    deepest: u32,
    max_depth: u32,
    guessing: bool,
    sources: bool,
    scope: Id,
    shell: Option<State>,
    last_stays: bool,
    counted: RefCell<HashSet<(Id, usize)>>,
    flow: Flow<'a>,
}

const fn join(a: u16, b: u16) -> u16 {
    let value = (a | b) & VALUE;
    let value = if value & DIRTY != 0 {
        DIRTY
    } else if value & CLEAN != 0 {
        CLEAN
    } else {
        value
    };
    value | (a & b & (INTEGER | READONLY)) | ((a | b) & (NUMBER | MAYBE_INTEGER))
}

const fn written(old: u16, value: u16) -> u16 {
    let value = if value & INTEGER != 0 {
        value & !MAYBE_KEPT
    } else if old & INTEGER != 0 {
        CLEAN | INTEGER | (value & NUMBER)
    } else {
        value & (VALUE | NUMBER)
    };
    value | (old & (MAYBE_INTEGER | READONLY))
}

const fn concat(a: u16, b: u16) -> u16 {
    let joined = join(a, b) & (VALUE | NUMBER);
    if is_count(a) && is_count(b) {
        joined
    } else {
        joined & VALUE
    }
}

const fn typed(value: u16, integer: bool) -> u16 {
    if integer {
        CLEAN | INTEGER | MAYBE_INTEGER | (value & NUMBER)
    } else {
        value & (VALUE | NUMBER)
    }
}

fn known_global(state: &State, at: usize) -> u16 {
    let earlier = state.globals.get(at);
    earlier.filter(|value| value & MAYBE_KEPT == 0).unwrap_or(0)
}

const ABSENT: Id = Id::MAX;

const fn is_count(value: u16) -> bool {
    value & NUMBER != 0 || value & VALUE == EMPTY
}

fn text_value(text: &str) -> u16 {
    if text.is_empty() {
        EMPTY
    } else if text.contains([' ', '\t', '\n', '*', '?', '[']) {
        DIRTY
    } else if text
        .strip_prefix('-')
        .unwrap_or(text)
        .bytes()
        .all(|b| b.is_ascii_digit())
    {
        CLEAN | NUMBER
    } else {
        CLEAN
    }
}

pub(super) fn has_braces(text: &str) -> bool {
    let Some((_, rest)) = text.split_once('{') else {
        return false;
    };
    rest.split_once('}')
        .is_some_and(|(inner, _)| inner.contains(',') || inner.contains(".."))
}

pub(super) fn analyse<'a>(
    tree: &Tree<'a>,
    analysis: Analysis,
    last_stays: bool,
    max_depth: u32,
) -> Option<Flow<'a>> {
    let mut names = HashMap::new();
    for &name in NUMERIC {
        let next = names.len();
        _ = names.entry(name).or_insert(next);
    }
    let numeric = names.len();
    for id in 0..tree.len() {
        if let Node::Command(Command::Func(func)) = tree.node(id) {
            for name in func_names(func) {
                let next = names.len();
                _ = names.entry(name).or_insert(next);
            }
        }
        let name = match tree.node(id) {
            Node::Part(WordPart::Param(param)) => param_name(param),
            Node::Assign(assign) => assign_name(assign),
            Node::Lit(lit) => Some(lit.value.as_str()),
            Node::Part(WordPart::Lit(lit)) => Some(
                lit.value
                    .split_once('=')
                    .map_or(lit.value.as_str(), |(name, _)| name),
            ),
            _ => None,
        };
        if let Some(name) = name
            && (is_name(name) || name.len() == 1)
        {
            let next = names.len();
            _ = names.entry(name).or_insert(next);
        }
    }
    let mut initial = vec![DIRTY; names.len()];
    for value in initial.iter_mut().take(numeric) {
        *value = CLEAN;
    }
    if tree.has_tests()
        && let Some(value) = names.get("status").and_then(|at| initial.get_mut(*at))
    {
        *value = CLEAN;
    }
    let mut engine = Engine {
        tree,
        names,
        initial,
        sets: vec![Vec::new()],
        known_sets: HashMap::new(),
        frames: Vec::new(),
        running: Numbers::default(),
        left: None,
        memo: HashMap::new(),
        steps: 0,
        depth: 0,
        deepest: 0,
        max_depth,
        guessing: false,
        sources: analysis == Analysis::Full,
        scope: 0,
        shell: None,
        last_stays,
        counted: RefCell::default(),
        flow: Flow::unknown(),
    };
    engine.run();
    let mut flow = engine.flow;
    flow.names = engine.names;
    (engine.deepest <= max_depth).then_some(flow)
}

impl Flow<'_> {
    fn unknown() -> Self {
        Self {
            values: HashMap::new(),
            dead_values: HashMap::new(),
            reached: HashSet::new(),
            skipped: HashSet::new(),
            called: HashSet::new(),
            integers: HashSet::new(),
            names: HashMap::new(),
        }
    }

    pub(super) fn without_analysis(tree: &Tree<'_>) -> Self {
        let special = NUMERIC.get(..ALWAYS_NUMERIC).unwrap_or_default();
        let mut flow = Self::unknown();
        for id in 0..tree.len() {
            if let Node::Part(WordPart::Param(param)) = tree.node(id)
                && param_name(param).is_some_and(|name| special.contains(&name))
            {
                _ = flow.values.insert(id, CLEAN);
            }
        }
        flow
    }

    pub(super) fn value(&self, id: Id) -> u16 {
        let seen = self.values.get(&id).or_else(|| self.dead_values.get(&id));
        seen.map_or(DIRTY, |value| value & VALUE)
    }

    pub(super) fn may_count(&self, id: Id) -> bool {
        self.values
            .get(&id)
            .is_some_and(|value| value & NUMBER != 0)
    }

    pub(super) fn is_readonly(&self, id: Id) -> bool {
        self.values
            .get(&id)
            .or_else(|| self.dead_values.get(&id))
            .is_some_and(|value| value & READONLY != 0)
    }

    pub(super) fn may_be_integer(&self, id: Id) -> bool {
        self.integers.contains(&id)
    }

    pub(super) fn is_dead(&self, id: Id) -> bool {
        self.skipped.contains(&id) && !self.reached.contains(&id)
    }

    pub(super) fn is_invoked(&self, id: Id) -> bool {
        self.called.contains(&id)
    }
}

impl<'a> Engine<'_, 'a> {
    fn run(&mut self) {
        let mut state = State {
            live: true,
            ..State::default()
        };
        self.children(0, &mut state);
        if let Some(left) = self.left.take() {
            self.merge(&mut state, left);
        }
        if state.live {
            let last: BTreeSet<Id> = state
                .funcs
                .iter()
                .flat_map(|(_, set)| self.members(set))
                .filter(|id| *id != ABSENT && !self.flow.called.contains(id))
                .collect();
            for id in last {
                let set = self.set(vec![id]);
                self.call(set, BTreeMap::new(), &mut state.clone());
            }
        }
        state = unknown();
        self.guessing = true;
        let called = self.flow.called.clone();
        for id in 0..self.tree.len() {
            if matches!(self.tree.node(id), Node::Command(Command::Func(_)))
                && !called.contains(&id)
            {
                let set = self.set(vec![id]);
                self.call(set, BTreeMap::new(), &mut state.clone());
            }
        }
        self.flow.called = called;
    }

    fn set(&mut self, ids: Vec<Id>) -> u32 {
        if let Some(at) = self.known_sets.get(&ids) {
            return *at;
        }
        let at = u32::try_from(self.sets.len()).unwrap_or_default();
        self.sets.push(ids.clone());
        _ = self.known_sets.insert(ids, at);
        at
    }

    fn members(&self, set: u32) -> Vec<Id> {
        self.sets.get(set as usize).cloned().unwrap_or_default()
    }

    fn merge(&mut self, into: &mut State, other: State) {
        if !other.is_open() {
            if !into.is_open() && other.lost {
                *into = other;
            }
            return;
        }
        if !into.is_open() {
            *into = other;
            return;
        }
        let locals = into.locals.changed(&other.locals);
        let vars = into.vars.changed(&other.vars);
        let funcs = into.funcs.changed(&other.funcs);
        let locals: Vec<(usize, u16)> = locals
            .into_iter()
            .map(|at| {
                let [a, b] = [&*into, &other].map(|state| {
                    let own = state.locals.get(at);
                    own.unwrap_or_else(|| self.shared(state, at))
                });
                (at, join(a, b))
            })
            .collect();
        for at in vars {
            let value = join(self.shared(into, at), self.shared(&other, at));
            into.vars.insert(at, value);
        }
        for (at, value) in locals {
            into.locals.insert(at, value);
        }
        for at in into.globals.changed(&other.globals) {
            let value = match (into.globals.get(at), other.globals.get(at)) {
                (Some(a), Some(b)) => join(a, b) | ((a | b) & MAYBE_KEPT),
                (Some(value), None) | (None, Some(value)) => value | MAYBE_KEPT,
                (None, None) => continue,
            };
            into.globals.insert(at, value);
        }
        for at in funcs {
            let (a, b) = (self.func(into, at), self.func(&other, at));
            let set = if a == b {
                a
            } else {
                let mut ids = self.members(a);
                ids.extend(self.members(b));
                if a == 0 || b == 0 {
                    ids.push(ABSENT);
                }
                ids.sort_unstable();
                ids.dedup();
                self.set(ids)
            };
            into.funcs.insert(at, set);
        }
    }

    fn look_scoped(&self, state: &State, at: usize) -> (u16, usize) {
        if !state.live && !state.lost {
            let value = if at < ALWAYS_NUMERIC { CLEAN } else { DIRTY };
            return (value, self.frames.len());
        }
        if let Some(value) = state.locals.get(at) {
            return (value, self.frames.len());
        }
        self.look_shared(state, at)
    }

    fn look_shared(&self, state: &State, at: usize) -> (u16, usize) {
        if let Some(value) = state.vars.get(at) {
            return (value, self.frames.len());
        }
        for (level, frame) in self.frames.iter().enumerate().rev() {
            let outer = &frame.outer;
            let own = frame.prefixed.get(&at).copied();
            let found = own.or_else(|| outer.locals.get(at).or_else(|| outer.vars.get(at)));
            if let Some(value) = found {
                return (value, level);
            }
        }
        (self.initial.get(at).copied().unwrap_or(DIRTY), 0)
    }

    fn look_func(&self, state: &State, at: usize) -> (u32, usize) {
        let mut level = self.frames.len();
        let mut state = state;
        loop {
            if let Some(set) = state.funcs.get(at) {
                return (set, level);
            }
            if state.ended && !state.lost {
                return (0, level);
            }
            let Some(frame) = level.checked_sub(1).and_then(|at| self.frames.get(at)) else {
                return (0, 0);
            };
            level -= 1;
            state = &frame.outer;
        }
    }

    fn scoped(&self, state: &State, at: usize) -> u16 {
        let (value, level) = self.look_scoped(state, at);
        for frame in self.frames.iter().skip(level) {
            _ = frame.needs.borrow_mut().scoped.insert(at, value);
        }
        value
    }

    fn shared(&self, state: &State, at: usize) -> u16 {
        let (value, level) = self.look_shared(state, at);
        for frame in self.frames.iter().skip(level) {
            _ = frame.needs.borrow_mut().shared.insert(at, value);
        }
        value
    }

    fn func(&self, state: &State, at: usize) -> u32 {
        let (set, level) = self.look_func(state, at);
        for frame in self.frames.iter().skip(level) {
            _ = frame.needs.borrow_mut().funcs.insert(at, set);
        }
        set
    }

    fn fits(&self, state: &State, needs: &Needs) -> bool {
        let scoped = &needs.scoped;
        let shared = &needs.shared;
        let funcs = &needs.funcs;
        scoped
            .iter()
            .all(|(at, value)| self.look_scoped(state, *at).0 == *value)
            && shared
                .iter()
                .all(|(at, value)| self.look_shared(state, *at).0 == *value)
            && funcs
                .iter()
                .all(|(at, set)| self.look_func(state, *at).0 == *set)
    }

    fn get(&self, state: &State, name: &str) -> u16 {
        self.names
            .get(name)
            .map_or(DIRTY, |at| self.scoped(state, *at))
    }

    fn put(&self, state: &mut State, name: &str, value: u16) {
        let Some(at) = self.names.get(name).copied().filter(|_| state.is_open()) else {
            return;
        };
        if value & NUMBER != 0 {
            _ = self.counted.borrow_mut().insert((self.scope, at));
        }
        _ = self.scoped(state, at);
        let old = state
            .locals
            .get(at)
            .unwrap_or_else(|| self.look_shared(state, at).0);
        state.slot(at).insert(at, written(old, value));
    }

    fn put_global(&self, state: &mut State, name: &str, value: u16) {
        let at = self.names.get(name).copied();
        let Some(at) = at.filter(|_| state.is_open() && !self.frames.is_empty()) else {
            self.put(state, name, value);
            return;
        };
        if state.locals.get(at).is_none() {
            self.put(state, name, value);
        } else {
            state
                .vars
                .insert(at, written(self.shared(state, at), value));
        }
        let earlier = known_global(state, at);
        state.globals.insert(at, written(earlier, value));
    }

    fn take_global(&self, state: &mut State, at: usize, value: u16, was_hidden: bool) {
        if was_hidden && !self.is_hidden(at) {
            let old = self.shared(state, at);
            let new = written(old, value);
            let is_certain = value & MAYBE_KEPT == 0;
            state
                .vars
                .insert(at, if is_certain { new } else { join(old, new) });
        }
        if !self.frames.is_empty() {
            let new = written(known_global(state, at), value);
            let new = match state.globals.get(at) {
                _ if value & MAYBE_KEPT == 0 => new,
                Some(old) => join(old, new) | (old & MAYBE_KEPT),
                None => value,
            };
            state.globals.insert(at, new);
        }
    }

    fn children(&mut self, id: Id, state: &mut State) {
        let tree = self.tree;
        for child in tree.children(id) {
            self.visit(child, state);
        }
    }

    fn isolated(&mut self, id: Id, state: &State) {
        let scope = std::mem::replace(&mut self.scope, id);
        self.apart(state, |engine, inner| engine.children(id, inner));
        self.scope = scope;
    }

    fn apart(&mut self, state: &State, visit: impl FnOnce(&mut Self, &mut State)) {
        let left = self.left.take();
        let returned = self.returned();
        let shell = self.shell.replace(state.clone());
        let mut inner = state.clone();
        inner.ended &= !inner.lost;
        visit(self, &mut inner);
        self.shell = shell;
        self.left = left;
        if let Some(frame) = self.frames.last_mut() {
            frame.returned = returned;
        }
    }

    fn visit(&mut self, id: Id, state: &mut State) {
        self.steps += 1;
        self.depth += 1;
        self.deepest = self.deepest.max(self.depth);
        if self.steps <= MAX_STEPS && self.deepest <= self.max_depth {
            self.look_into(id, state);
        }
        self.depth -= 1;
    }

    fn look_into(&mut self, id: Id, state: &mut State) {
        if !self.guessing && matches!(self.tree.node(id), Node::Stmt(_)) {
            let seen = if state.live {
                &mut self.flow.reached
            } else {
                &mut self.flow.skipped
            };
            _ = seen.insert(id);
        }
        match self.tree.node(id) {
            Node::Comment(_) | Node::Lit(_) => {}
            Node::Stmt(stmt) if stmt.background || stmt.coprocess || stmt.disown => {
                self.isolated(id, state);
            }
            Node::Stmt(_) => {
                let (redirects, others): (Vec<Id>, Vec<Id>) = self
                    .tree
                    .children(id)
                    .partition(|id| matches!(self.tree.node(*id), Node::Redirect(_)));
                for child in redirects.into_iter().chain(others) {
                    self.visit(child, state);
                }
            }
            Node::Command(cmd) => self.command(id, cmd, state),
            Node::Part(part) => self.part(id, part, state),
            Node::Arithm(expr) => self.arithm(id, expr, state),
            Node::Assign(assign) => self.assign(id, assign, state),
            Node::Redirect(redir) => {
                self.children(id, state);
                if redir.op != Token::DplIn
                    && let Some(name) = redir
                        .fd
                        .as_ref()
                        .and_then(|n| n.value.strip_prefix('{')?.strip_suffix('}'))
                {
                    self.set_flag(state, name, INTEGER);
                }
            }
            _ => self.children(id, state),
        }
    }

    fn part(&mut self, id: Id, part: &'a WordPart, state: &mut State) {
        match part {
            WordPart::Param(param) => {
                let name = param_name(param).filter(|_| param.names.is_none());
                let value = name.map_or(DIRTY, |name| self.get(state, name));
                let value = value & (VALUE | NUMBER | READONLY);
                let values = if state.live {
                    &mut self.flow.values
                } else {
                    &mut self.flow.dead_values
                };
                let seen = values.entry(id).or_insert(value);
                *seen = join(*seen, value);
                self.children(id, state);
            }
            WordPart::Lit(lit) if self.is_appended(id) => {
                let value = self.get(state, &lit.value);
                let here = self
                    .names
                    .get(lit.value.as_str())
                    .is_some_and(|at| self.counted.borrow().contains(&(self.scope, *at)));
                if here && state.live && value & NUMBER != 0 {
                    _ = self.flow.values.insert(id, value & (VALUE | NUMBER));
                }
            }
            WordPart::Cmd(subst) if !subst.forks() => self.children(id, state),
            WordPart::Cmd(_) | WordPart::Proc(_) => self.isolated(id, state),
            _ => self.children(id, state),
        }
    }

    fn is_appended(&self, id: Id) -> bool {
        let tree = self.tree;
        let mut above = tree.ancestors(id).map(|id| tree.node(id));
        matches!(above.next(), Some(Node::Word(word)) if word.parts.len() == 1)
            && matches!(above.next(), Some(Node::Assign(assign)) if assign.append)
    }

    fn arithm(&mut self, id: Id, expr: &'a ArithmExpr, state: &mut State) {
        self.children(id, state);
        let parent = self.tree.parent(id).map(|id| self.tree.node(id));
        if matches!(parent, Some(Node::Command(Command::Let(_)))) && before_comment(self.tree, id) {
            return;
        }
        let target = match expr {
            ArithmExpr::Binary(expr) if is_assign_op(expr.op) => &expr.x,
            ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => &expr.x,
            ArithmExpr::Word(word) => {
                for name in quoted_targets(word) {
                    self.put(state, name, CLEAN | NUMBER);
                }
                return;
            }
            _ => return,
        };
        if let ArithmExpr::Word(word) = target
            && let Some(name) = arithm_name(word)
        {
            self.put(state, name, CLEAN | NUMBER);
        }
    }

    fn word_value(&self, word: &'a Word, state: &State) -> u16 {
        if !brace_spans(word).is_empty() {
            return DIRTY;
        }
        word.parts.iter().fold(EMPTY, |value, part| {
            concat(value, self.part_value(part, state))
        })
    }

    fn part_value(&self, part: &'a WordPart, state: &State) -> u16 {
        match part {
            WordPart::Lit(lit) => {
                let value = text_value(&lit.value);
                let digits = lit.value.contains('\\') && is_number(&unescape(&lit.value, false));
                value | if digits { NUMBER } else { 0 }
            }
            WordPart::Single(single) if single.dollar => text_value(&decoded(&single.value)),
            WordPart::Single(single) => text_value(&single.value),
            WordPart::Double(double) => double.parts.iter().fold(EMPTY, |value, part| {
                concat(value, self.part_value(part, state))
            }),
            WordPart::Param(param) if param.simple() => param_name(param).map_or(DIRTY, |name| {
                let number = if matches!(name, "#" | "$" | "!" | "?") {
                    NUMBER
                } else {
                    0
                };
                self.get(state, name) & (VALUE | NUMBER) | number
            }),
            WordPart::Arithm(_) => CLEAN | NUMBER,
            _ => DIRTY,
        }
    }

    fn assigned_value(&self, assign: &'a Assign, state: &State) -> u16 {
        if assign.array.is_some() || assign.index.is_some() {
            return DIRTY;
        }
        let value = assign
            .value
            .as_ref()
            .map_or(EMPTY, |word| self.word_value(word, state));
        match assign_name(assign) {
            Some(name) if assign.append => concat(self.get(state, name), value),
            _ => value,
        }
    }

    fn assign(&mut self, id: Id, assign: &'a Assign, state: &mut State) {
        self.children(id, state);
        if assign.naked || compares(assign) {
            return;
        }
        if let Some(name) = assign_name(assign) {
            if assign.append && self.get(state, name) & MAYBE_INTEGER != 0 {
                _ = self.flow.integers.insert(id);
            }
            let value = self.assigned_value(assign, state);
            self.put(state, name, value);
        }
    }

    fn list(&mut self, id: Id, name: &str, state: &mut State) {
        let found = self
            .tree
            .children(id)
            .find(|id| matches!(self.tree.node(*id), Node::List(list) if list == name));
        if let Some(found) = found {
            self.children(found, state);
        }
    }

    fn command(&mut self, id: Id, cmd: &'a Command, state: &mut State) {
        match cmd {
            Command::Call(_) => self.simple(id, cmd, state),
            Command::Decl(_) => self.declare(id, cmd, state),
            Command::If(_) => self.branch(id, state),
            Command::While(_) => {
                self.list(id, "cond", state);
                let mut after = state.clone();
                self.list(id, "do", &mut after);
                self.list(id, "cond", &mut after);
                let mut again = after.clone();
                self.list(id, "do", &mut again);
                self.list(id, "cond", &mut again);
                self.merge(state, after);
                self.merge(state, again);
            }
            Command::For(cmd) => self.for_loop(id, &cmd.header, state),
            Command::Case(_) => self.case(id, state),
            Command::Subshell(_) | Command::Coproc(_) => self.isolated(id, state),
            Command::Binary(cmd) => self.binary(id, cmd.op, state),
            Command::Func(func) => {
                let is_closed = state.is_closed();
                for name in func_names(func).filter(|_| !is_closed) {
                    let set = self.set(vec![id]);
                    if let Some(at) = self.names.get(name) {
                        state.funcs.insert(*at, set);
                    }
                }
                let body = self.stmts(id).next();
                if let Some(body) = body {
                    self.after_body(body, state);
                }
            }
            _ => self.children(id, state),
        }
    }

    fn stmts(&self, id: Id) -> impl Iterator<Item = Id> + use<'_, 'a> {
        let tree = self.tree;
        tree.children(id)
            .filter(|id| matches!(tree.node(*id), Node::Stmt(_)))
    }

    fn joined(&self, body: Id) -> Option<(Id, Token)> {
        self.tree
            .children(body)
            .find_map(|id| match self.tree.node(id) {
                Node::Command(Command::Binary(cmd)) => Some((id, cmd.op)),
                _ => None,
            })
    }

    fn after_body(&mut self, body: Id, state: &mut State) {
        let Some((binary, op)) = self.joined(body) else {
            let tree = self.tree;
            for part in tree.children(body) {
                if matches!(tree.node(part), Node::Redirect(_)) {
                    self.visit(part, state);
                }
            }
            return;
        };
        let sides: Vec<Id> = self.stmts(binary).collect();
        let [first, second] = sides.as_slice() else {
            return;
        };
        self.after_body(*first, state);
        let mut after = state.clone();
        self.visit(*second, &mut after);
        if matches!(op, Token::AndAnd | Token::OrOr) {
            self.merge(state, after);
        }
    }

    fn body(&self, func: Id) -> Option<Id> {
        let mut body = self.stmts(func).next()?;
        while let Some((binary, _)) = self.joined(body) {
            body = self.stmts(binary).next()?;
        }
        Some(body)
    }

    fn branch(&mut self, id: Id, state: &mut State) {
        self.list(id, "cond", state);
        let mut then = state.clone();
        self.list(id, "then", &mut then);
        let els = self
            .tree
            .children(id)
            .find(|id| matches!(self.tree.node(*id), Node::List("else")));
        if let Some(els) = els {
            let has_cond = self.tree.children(els).any(|id| {
                matches!(self.tree.node(id), Node::List("cond"))
                    && self.tree.within(id).next().is_some()
            });
            if has_cond {
                self.branch(els, state);
            } else {
                self.list(els, "then", state);
            }
        }
        self.merge(state, then);
    }

    fn for_loop(&mut self, id: Id, header: &'a Loop, state: &mut State) {
        let name = match header {
            Loop::Words(iter) => {
                self.list(id, "in", state);
                let value = if iter.items.is_empty() {
                    DIRTY
                } else {
                    let mut value = EMPTY;
                    for word in &iter.items {
                        if !quoted(word) {
                            value = DIRTY;
                            break;
                        }
                        value = join(value, self.word_value(word, state));
                    }
                    value
                };
                iter.names.first().map(|name| (name.value.as_str(), value))
            }
            Loop::CStyle(_) => {
                self.expressions(id, state);
                None
            }
        };
        let mut after = state.clone();
        for _ in 0..2 {
            if let Some((name, value)) = name {
                self.put(&mut after, name, value);
            }
            self.list(id, "do", &mut after);
            self.expressions(id, &mut after);
        }
        self.merge(state, after);
    }

    fn expressions(&mut self, id: Id, state: &mut State) {
        let tree = self.tree;
        for child in tree.children(id) {
            if matches!(self.tree.node(child), Node::List("expr")) {
                self.children(child, state);
            }
        }
    }

    fn case(&mut self, id: Id, state: &mut State) {
        let tree = self.tree;
        let mut falling: Option<State> = None;
        let mut out: Option<State> = None;
        let mut complete = false;
        for child in tree.children(id) {
            let Node::CaseItem(item) = self.tree.node(child) else {
                self.visit(child, state);
                continue;
            };
            let mut inner = if complete { unknown() } else { state.clone() };
            for (pattern, word) in tree.words(child) {
                self.visit(pattern, state);
                complete |= item.op != Token::DblSemiAnd && is_anything(word);
            }
            if let Some(falling) = falling.take() {
                self.merge(&mut inner, falling);
            }
            self.list(child, "list", &mut inner);
            if item.op == Token::SemiAnd {
                falling = Some(inner);
            } else {
                match &mut out {
                    Some(out) => self.merge(out, inner),
                    None => out = Some(inner),
                }
            }
        }
        let mut result = if complete { unknown() } else { state.clone() };
        for other in [out, falling].into_iter().flatten() {
            self.merge(&mut result, other);
        }
        *state = result;
    }

    fn binary(&mut self, id: Id, op: Token, state: &mut State) {
        let sides: Vec<Id> = self.tree.children(id).collect();
        if matches!(op, Token::Or | Token::OrAnd) {
            let last = sides.last().copied().filter(|_| self.last_stays);
            for side in sides.into_iter().filter(|side| Some(*side) != last) {
                self.apart(state, |engine, inner| engine.visit(side, inner));
            }
            if let Some(last) = last {
                self.visit(last, state);
            }
            return;
        }
        let mut sides = sides.into_iter();
        if let Some(first) = sides.next() {
            self.visit(first, state);
        }
        for side in sides {
            let mut after = state.clone();
            self.visit(side, &mut after);
            self.merge(state, after);
        }
    }

    fn set_flag(&self, state: &mut State, name: &str, flag: u16) {
        if let Some(at) = self.names.get(name).filter(|_| state.is_open()) {
            let number = self.scoped(state, *at) & NUMBER;
            let readonly = self.scoped(state, *at) & READONLY;
            state
                .slot(*at)
                .insert(*at, CLEAN | flag | number | readonly);
        }
    }

    fn make_readonly(&self, state: &mut State, name: &str) {
        if let Some(at) = self.names.get(name).filter(|_| state.is_open()) {
            let old = self.scoped(state, *at);
            state.slot(*at).insert(*at, old | READONLY);
        }
    }

    fn drop_flags(&self, state: &mut State, name: &str, flags: u16) {
        if let Some(at) = self.names.get(name).filter(|_| state.is_open()) {
            let old = self.scoped(state, *at);
            state.slot(*at).insert(*at, old & !flags);
        }
    }

    fn make_local(&self, state: &mut State, name: &str) {
        if let Some(at) = self.names.get(name).filter(|_| state.is_open())
            && !self.frames.is_empty()
            && state.locals.get(*at).is_none()
        {
            state.locals.insert(*at, EMPTY);
        }
    }

    fn children_of_assigns(&mut self, id: Id, state: &mut State) {
        let tree = self.tree;
        for child in tree.children(id) {
            if matches!(self.tree.node(child), Node::Assign(_)) {
                self.children(child, state);
            } else {
                self.visit(child, state);
            }
        }
    }

    fn declare(&mut self, id: Id, cmd: &'a Command, state: &mut State) {
        let Command::Decl(decl) = cmd else {
            return;
        };
        let flags = flags(decl);
        let variant = decl.variant.value.as_str();
        let global = matches!(variant, "declare" | "typeset") && flags.contains('g');
        let integer = flags.contains('i') && variant != "export";
        let local = matches!(variant, "declare" | "typeset" | "local") && !global;
        self.children_of_assigns(id, state);
        let values: Vec<_> = decl
            .args
            .iter()
            .filter_map(|arg| Some((arg, assign_name(arg)?)))
            .map(|(arg, name)| (name, (!arg.naked).then(|| self.assigned_value(arg, state))))
            .collect();
        for (name, value) in values {
            if local {
                self.make_local(state, name);
            }
            match value {
                Some(value) if global => {
                    self.put_global(state, name, typed(value, integer));
                }
                Some(value) => self.put(state, name, value),
                None if global && integer => {
                    self.put_global(state, name, typed(CLEAN, integer));
                }
                None => {}
            }
        }
        let readonly = variant == "readonly" || (flags.contains('r') && variant != "export");
        let readonly = readonly && !flags.contains('f');
        let text = decl.args.iter().any(|arg| {
            arg.naked
                && arg
                    .value
                    .as_ref()
                    .and_then(literal)
                    .is_some_and(|flag| flag.starts_with('+') && flag.contains('i'))
        });
        for arg in &decl.args {
            let quoted = || leading_name(arg.value.as_ref().and_then(plain)?);
            let Some(name) = assign_name(arg).or_else(quoted) else {
                continue;
            };
            if global && self.hides(state, name) {
                continue;
            }
            if integer {
                self.set_flag(state, name, INTEGER | MAYBE_INTEGER);
            } else if text {
                self.drop_flags(state, name, INTEGER | MAYBE_INTEGER);
            }
            if readonly {
                self.make_readonly(state, name);
            }
        }
    }

    fn simple(&mut self, id: Id, cmd: &'a Command, state: &mut State) {
        let Command::Call(call) = cmd else {
            return;
        };
        let name = super::words::command_name(cmd);
        let mut inside = BTreeMap::new();
        if call.args.is_empty() {
            self.children(id, state);
        } else {
            let tree = self.tree;
            let assigns = |child: &Id| matches!(tree.node(*child), Node::Assign(_));
            let targets = call.assigns.iter().filter_map(assign_name);
            let targets: Vec<usize> = targets
                .filter_map(|name| self.names.get(name).copied())
                .collect();
            let before: Vec<_> = targets
                .iter()
                .map(|at| (*at, state.slot(*at).get(*at)))
                .collect();
            for child in tree.children(id).filter(assigns) {
                self.visit(child, state);
            }
            for (at, old) in before {
                let value = state.slot(at).replace(at, old);
                _ = inside.entry(at).or_insert_with(|| value.unwrap_or(DIRTY));
            }
            let sourced = |child: &Id| matches!(tree.node(*child), Node::Stmt(_));
            for child in tree.children(id).filter(|child| !assigns(child)) {
                if self.sources || !sourced(&child) {
                    self.visit(child, state);
                }
            }
        }
        if let Some(name) = name {
            let set = invoked(&call.args)
                .and_then(|name| self.names.get(name.as_str()))
                .map_or(0, |at| self.func(state, *at));
            if ends(&call.args) || set == 0 {
                self.builtin(&name, &call.args, state);
            } else {
                self.call(set, inside, state);
            }
        }
    }

    fn builtin(&mut self, name: &str, words: &'a [Word], state: &mut State) {
        let args = words.get(1..).unwrap_or_default();
        let first = bare_words(words);
        let end = first.first().map(String::as_str);
        match end
            .filter(|name| matches!(*name, "exit" | "return"))
            .unwrap_or(name)
        {
            "exit" if end == Some("exit") => *state = unknown(),
            "return" if end == Some("return") => {
                if self.frames.is_empty() {
                    let mut left = std::mem::replace(state, unknown());
                    if let Some(old) = self.left.take() {
                        self.merge(&mut left, old);
                    }
                    self.left = Some(left);
                } else {
                    let mut returned = std::mem::replace(state, unknown());
                    if let Some(old) = self.returned() {
                        self.merge(&mut returned, old);
                    }
                    if let Some(frame) = self.frames.last_mut() {
                        frame.returned = Some(returned);
                    }
                }
            }
            _ if words.first().and_then(bare).is_none() => {}
            "unset" => {
                for name in args.iter().filter_map(plain) {
                    if let Some(at) = self.names.get(name) {
                        state.funcs.insert(*at, 0);
                    }
                }
                self.assigning(name, args, state);
            }
            "read" | "mapfile" | "readarray" | "printf" => {
                self.assigning(name, args, state);
            }
            "wait" => {
                if let Some(target) = waited(args) {
                    self.put(state, target, CLEAN | NUMBER);
                }
            }
            "builtin" => {
                if let Some(name) = args.first().and_then(bare) {
                    self.declared(&name, args, state);
                }
            }
            _ => self.declared(name, words, state),
        }
    }

    fn declared(&self, name: &str, words: &'a [Word], state: &mut State) {
        if !matches!(
            name,
            "export" | "readonly" | "declare" | "typeset" | "local"
        ) {
            return;
        }
        let mut flags = words.iter().filter_map(plain);
        let global = matches!(name, "declare" | "typeset")
            && flags.any(|flag| flag.starts_with('-') && flag.contains('g'));
        let local = matches!(name, "declare" | "typeset" | "local") && !global;
        let has = |letter| {
            name != "export"
                && words
                    .iter()
                    .filter_map(plain)
                    .any(|flag| flag.starts_with('-') && flag.contains(letter))
        };
        let integer = has('i');
        let readonly = (name == "readonly" || has('r')) && !has('f');
        for word in words.iter().skip(1) {
            let Some((WordPart::Lit(first), rest)) = word.parts.split_first() else {
                continue;
            };
            let Some((target, text)) = first.value.split_once('=') else {
                if rest.is_empty() && is_name(&first.value) {
                    if integer {
                        self.set_flag(state, &first.value, INTEGER | MAYBE_INTEGER);
                    }
                    if readonly {
                        self.make_readonly(state, &first.value);
                    }
                }
                continue;
            };
            let target = target.strip_suffix('+').unwrap_or(target);
            if !is_name(target) {
                continue;
            }
            if local {
                self.make_local(state, target);
            }
            let start = if text.starts_with('(') {
                DIRTY
            } else {
                text_value(text)
            };
            let value = rest.iter().fold(start, |value, part| {
                concat(value, self.part_value(part, state))
            });
            let value = if first
                .value
                .get(target.len()..)
                .is_some_and(|rest| rest.starts_with('+'))
            {
                concat(self.get(state, target), value)
            } else {
                value
            };
            if global {
                self.put_global(state, target, typed(value, integer));
                if self.hides(state, target) {
                    continue;
                }
            } else {
                self.put(state, target, value);
            }
            if integer {
                self.set_flag(state, target, INTEGER | MAYBE_INTEGER);
            }
            if readonly {
                self.make_readonly(state, target);
            }
        }
    }

    fn assigning(&self, name: &str, args: &'a [Word], state: &mut State) {
        let words: Vec<Option<&str>> = args.iter().map(plain).collect();
        let mut targets = Vec::new();
        match name {
            "printf" => {
                if let [Some("-v"), Some(target), ..] = words.as_slice() {
                    targets.push(*target);
                }
            }
            _ => targets.extend(words.iter().flatten().filter(|word| is_name(word)).copied()),
        }
        let value = if name == "unset" { EMPTY } else { DIRTY };
        for target in targets {
            if name == "unset" && words.first() != Some(&Some("-f")) {
                self.drop_flags(state, target, INTEGER | MAYBE_INTEGER | READONLY);
            }
            self.put(state, target, value);
        }
    }

    fn returned(&mut self) -> Option<State> {
        self.frames
            .last_mut()
            .and_then(|frame| frame.returned.take())
    }

    fn call(&mut self, set: u32, prefixed: BTreeMap<usize, u16>, state: &mut State) {
        let closed = state.is_closed();
        if (!state.live && !state.lost && !self.guessing)
            || self.frames.len() > 60
            || self.steps > MAX_STEPS_IN_CALLS
        {
            return;
        }
        if self.running.contains(set) {
            self.refuse(set);
            return;
        }
        let live = state.live || state.lost;
        let shell = self.shell.take();
        let start = State {
            live,
            ..State::default()
        };
        self.running.insert(set);
        self.frames.push(Frame {
            func: set,
            outer: std::mem::take(state),
            prefixed,
            needs: RefCell::default(),
            refused: Numbers::default(),
            entered: Numbers::default(),
            returned: None,
        });
        let mut work = 0;
        let known = self.memo.get(&set).and_then(|results| {
            let is_exact = |seen: &&Seen| {
                seen.refused.is_within(&self.running)
                    && seen.entered.shares_none_with(&self.running)
            };
            let mut fits = results.iter().filter(|seen| {
                work += 1 + seen.needs.len();
                seen.live == live && self.fits(&start, &seen.needs)
            });
            let enough = results.len() >= MOST_RESULTS;
            let seen = fits.find(|seen| enough || is_exact(seen))?;
            if self.frames.len() > 1 {
                self.pass_on(&start, &seen.needs);
            }
            Some((
                seen.result.clone(),
                seen.refused.clone(),
                seen.entered.clone(),
            ))
        });
        self.steps += work;
        let is_known = known.is_some();
        let result = if let Some((result, refused, entered)) = known {
            if let Some(frame) = self.frames.last_mut() {
                frame.refused = refused;
                frame.entered = entered;
            }
            result
        } else {
            self.run_all(set, &start)
        };
        self.shell = shell;
        let Some(frame) = self.frames.pop() else {
            return;
        };
        self.running.remove(set);
        if let Some(outer) = self.frames.last_mut() {
            outer.refused.extend(&frame.refused);
            outer.refused.remove(outer.func);
            outer.entered.extend(&frame.entered);
            outer.entered.insert(set);
        }
        *state = frame.outer;
        if result.ended && !closed {
            *state = State {
                live: false,
                ended: true,
                lost: true,
                ..self.shell.clone().unwrap_or_default()
            };
        } else if !closed {
            for (at, value) in result.vars.iter() {
                if !frame.prefixed.contains_key(&at) && !self.is_local(state, at) {
                    state.vars.insert(at, value);
                }
            }
            for (at, value) in result.globals.iter() {
                let was_hidden = frame.prefixed.contains_key(&at) || self.is_local(state, at);
                self.take_global(state, at, value, was_hidden);
            }
            for (at, set) in result.funcs.iter() {
                state.funcs.insert(at, set);
            }
        }
        if !is_known {
            self.memo.entry(set).or_default().push(Seen {
                live,
                needs: frame.needs.into_inner(),
                refused: frame.refused,
                entered: frame.entered,
                result,
            });
        }
    }

    fn refuse(&mut self, set: u32) {
        if let Some(frame) = self.frames.last_mut().filter(|frame| frame.func != set) {
            frame.refused.insert(set);
        }
    }

    fn pass_on(&self, start: &State, needs: &Needs) {
        for at in needs.scoped.keys() {
            _ = self.scoped(start, *at);
        }
        for at in needs.shared.keys() {
            _ = self.shared(start, *at);
        }
        for at in needs.funcs.keys() {
            _ = self.func(start, *at);
        }
    }

    fn is_local(&self, state: &State, at: usize) -> bool {
        let around = self.frames.iter().map(|frame| &frame.outer);
        around
            .chain([state])
            .any(|state| state.locals.get(at).is_some())
    }

    fn hides(&self, state: &State, name: &str) -> bool {
        let at = self.names.get(name);
        at.is_some_and(|at| state.locals.get(*at).is_some())
    }

    fn is_hidden(&self, at: usize) -> bool {
        self.frames
            .iter()
            .any(|frame| frame.prefixed.contains_key(&at) || frame.outer.locals.get(at).is_some())
    }

    fn run_all(&mut self, set: u32, start: &State) -> State {
        let mut result: Option<State> = None;
        for id in self.members(set) {
            if id != ABSENT {
                _ = self.flow.called.insert(id);
            }
            let mut inner = start.clone();
            let scope = std::mem::replace(&mut self.scope, id);
            if let Some(body) = Some(id)
                .filter(|id| *id != ABSENT)
                .and_then(|id| self.body(id))
            {
                let tree = self.tree;
                for part in tree.children(body) {
                    if !matches!(tree.node(part), Node::Redirect(_)) {
                        self.visit(part, &mut inner);
                    }
                }
            }
            self.scope = scope;
            if let Some(returned) = self.returned() {
                self.merge(&mut inner, returned);
            }
            inner.locals = Pages::default();
            match &mut result {
                Some(result) => self.merge(result, inner),
                None => result = Some(inner),
            }
        }
        result.unwrap_or_else(|| start.clone())
    }
}

fn waited(args: &[Word]) -> Option<&str> {
    let flags = args.iter().position(|word| {
        plain(word)
            .and_then(|flag| flag.strip_prefix('-')?.strip_suffix('p'))
            .is_some_and(|flags| flags.bytes().all(|flag| matches!(flag, b'f' | b'n')))
    })?;
    args.get(flags + 1)
        .and_then(plain)
        .filter(|name| is_name(name))
}

fn flags(decl: &DeclClause) -> String {
    decl.args
        .iter()
        .filter(|arg| arg.naked)
        .filter_map(|arg| arg.value.as_ref().and_then(literal))
        .filter(|flag| flag.starts_with('-'))
        .collect()
}

fn unknown() -> State {
    State {
        ended: true,
        ..State::default()
    }
}

fn quoted(word: &Word) -> bool {
    word.parts.iter().all(|part| {
        matches!(
            part,
            WordPart::Lit(_) | WordPart::Single(_) | WordPart::Double(_) | WordPart::Arithm(_)
        )
    })
}

fn is_anything(word: &Word) -> bool {
    matches!(word.parts.as_slice(), [WordPart::Lit(lit)] if lit.value.bytes().all(|b| b == b'*'))
}

pub(super) fn bare(word: &Word) -> Option<String> {
    word.parts
        .iter()
        .map(|part| match part {
            WordPart::Lit(_) => super::words::part_literal(part, false),
            _ => None,
        })
        .collect()
}

fn bare_words(words: &[Word]) -> Vec<String> {
    let skip = usize::from(words.first().and_then(plain) == Some("builtin"));
    words.iter().skip(skip).map_while(bare).take(1).collect()
}

fn ends(words: &[Word]) -> bool {
    matches!(
        bare_words(words).first().map(String::as_str),
        Some("exit" | "return")
    )
}

fn invoked(words: &[Word]) -> Option<String> {
    let skip = usize::from(matches!(
        words.first().and_then(plain),
        Some("builtin" | "command")
    ));
    words.get(skip).and_then(bare)
}

pub(super) const fn plain(word: &Word) -> Option<&str> {
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => Some(lit.value.as_str()),
        [WordPart::Single(single)] => Some(single.value.as_str()),
        [WordPart::Double(double)] => match double.parts.as_slice() {
            [WordPart::Lit(lit)] => Some(lit.value.as_str()),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn func_names(func: &FuncDecl) -> impl Iterator<Item = &str> {
    func.names.iter().map(|name| name.value.as_str())
}

pub(super) const fn is_assign_op(op: Token) -> bool {
    matches!(
        op,
        Token::Assgn
            | Token::AddAssgn
            | Token::SubAssgn
            | Token::MulAssgn
            | Token::QuoAssgn
            | Token::RemAssgn
            | Token::AndAssgn
            | Token::OrAssgn
            | Token::XorAssgn
            | Token::ShlAssgn
            | Token::ShrAssgn
    )
}

fn quoted_targets(word: &Word) -> Vec<&str> {
    let text = match word.parts.first() {
        Some(WordPart::Single(single)) => single.value.as_str(),
        Some(WordPart::Double(double)) => match double.parts.first() {
            Some(WordPart::Lit(lit)) => lit.value.as_str(),
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_alphanumeric() || c == '_') {
        rest = rest.get(at..).unwrap_or_default();
        let size = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        let (name, after) = rest.split_at_checked(size).unwrap_or_default();
        rest = after;
        let next = after.trim_start();
        let op = next.trim_start_matches(['+', '-', '*', '/', '%', '&', '|', '^']);
        let sets = next.starts_with("++")
            || next.starts_with("--")
            || (op.starts_with('=') && !op.starts_with("=="));
        if sets && is_name(name) {
            names.push(name);
        }
    }
    names
}

pub(super) fn arithm_name(word: &Word) -> Option<&str> {
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => Some(lit.value.as_str()),
        [WordPart::Param(param)] if param.naked_index() => param_name(param),
        _ => None,
    }
}
