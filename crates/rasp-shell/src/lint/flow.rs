use std::collections::{HashMap, HashSet};

use super::tree::{Id, Tree};
use super::words::{assign_name, is_name, literal, param_name};
use crate::ast::{ArithmExpr, Assign, Command, FuncDecl, Loop, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) const EMPTY: u8 = 1;
pub(super) const CLEAN: u8 = 2;
pub(super) const DIRTY: u8 = 4;
const INTEGER: u8 = 8;
const VALUE: u8 = EMPTY | CLEAN | DIRTY;
const MAX_STEPS: usize = 3_000_000;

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

#[derive(Clone, PartialEq, Eq, Hash)]
struct State {
    live: bool,
    vars: Vec<u8>,
    scopes: Vec<Vec<(usize, u8)>>,
    funcs: Vec<u32>,
}

impl State {
    fn get(&self, at: usize) -> u8 {
        self.get_within(at, self.scopes.len())
    }

    fn get_within(&self, at: usize, depth: usize) -> u8 {
        if !self.live {
            return if at < ALWAYS_NUMERIC { CLEAN } else { DIRTY };
        }
        self.scopes
            .iter()
            .take(depth)
            .rev()
            .find_map(|scope| scope.iter().find(|(local, _)| *local == at))
            .map(|(_, value)| *value)
            .or_else(|| self.vars.get(at).copied())
            .unwrap_or(DIRTY)
    }

    fn slot(&mut self, at: usize) -> Option<&mut u8> {
        self.scopes
            .last_mut()
            .and_then(|scope| scope.iter_mut().find(|(local, _)| *local == at))
            .map(|(_, value)| value)
            .or_else(|| self.vars.get_mut(at))
    }
}

struct Frame {
    func: u32,
    returned: Option<State>,
}

pub(super) struct Flow<'a> {
    values: HashMap<Id, u8>,
    reached: HashSet<Id>,
    skipped: HashSet<Id>,
    called: HashSet<Id>,
    pub(super) names: HashMap<&'a str, usize>,
}

struct Engine<'t, 'a> {
    tree: &'t Tree<'a>,
    names: HashMap<&'a str, usize>,
    initial: Vec<u8>,
    sets: Vec<Vec<Id>>,
    frames: Vec<Frame>,
    left: Option<State>,
    memo: HashMap<(u32, State), State>,
    steps: usize,
    guessing: bool,
    flow: Flow<'a>,
}

const fn join(a: u8, b: u8) -> u8 {
    let value = (a | b) & VALUE;
    let value = if value & DIRTY != 0 {
        DIRTY
    } else if value & CLEAN != 0 {
        CLEAN
    } else {
        value
    };
    value | (a & b & INTEGER)
}

const fn concat(a: u8, b: u8) -> u8 {
    join(a, b) & VALUE
}

fn text_value(text: &str) -> u8 {
    if text.is_empty() {
        EMPTY
    } else if text.contains([' ', '\t', '\n', '*', '?', '[']) {
        DIRTY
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

pub(super) fn analyse<'a>(tree: &Tree<'a>, bats: bool) -> Flow<'a> {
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
        *value = CLEAN | INTEGER;
    }
    if bats && let Some(value) = names.get("status").and_then(|at| initial.get_mut(*at)) {
        *value = CLEAN;
    }
    let mut engine = Engine {
        tree,
        names,
        initial,
        sets: vec![Vec::new()],
        frames: Vec::new(),
        left: None,
        memo: HashMap::new(),
        steps: 0,
        guessing: false,
        flow: Flow {
            values: HashMap::new(),
            reached: HashSet::new(),
            skipped: HashSet::new(),
            called: HashSet::new(),
            names: HashMap::new(),
        },
    };
    engine.run();
    let mut flow = engine.flow;
    flow.names = engine.names;
    flow
}

impl Flow<'_> {
    pub(super) fn value(&self, id: Id) -> u8 {
        self.values.get(&id).copied().unwrap_or(DIRTY)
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
            vars: self.initial.clone(),
            scopes: Vec::new(),
            funcs: vec![0; self.names.len()],
        };
        self.children(0, &mut state);
        if let Some(left) = self.left.take() {
            self.merge(&mut state, left);
        }
        if state.live {
            let last: Vec<u32> = state
                .funcs
                .iter()
                .copied()
                .filter(|set| *set != 0)
                .collect();
            for set in last {
                if self
                    .members(set)
                    .iter()
                    .any(|id| !self.flow.called.contains(id))
                {
                    self.call(set, &mut state.clone());
                }
            }
        } else {
            state = self.unknown();
        }
        self.guessing = true;
        let called = self.flow.called.clone();
        for id in 0..self.tree.len() {
            if matches!(self.tree.node(id), Node::Command(Command::Func(_)))
                && !called.contains(&id)
            {
                let set = self.set(vec![id]);
                self.call(set, &mut state.clone());
            }
        }
        self.flow.called = called;
    }

    fn unknown(&self) -> State {
        State {
            live: false,
            vars: self.initial.clone(),
            scopes: Vec::new(),
            funcs: vec![0; self.names.len()],
        }
    }

    fn set(&mut self, ids: Vec<Id>) -> u32 {
        let at = self.sets.iter().position(|set| *set == ids);
        let at = at.unwrap_or_else(|| {
            self.sets.push(ids);
            self.sets.len() - 1
        });
        u32::try_from(at).unwrap_or_default()
    }

    fn members(&self, set: u32) -> Vec<Id> {
        self.sets.get(set as usize).cloned().unwrap_or_default()
    }

    fn merge(&mut self, into: &mut State, other: State) {
        if !other.live {
            return;
        }
        if !into.live {
            *into = other;
            return;
        }
        for depth in 0..into.scopes.len() {
            let mut names: Vec<usize> = Vec::new();
            for state in [&*into, &other] {
                names.extend(
                    state
                        .scopes
                        .get(depth)
                        .into_iter()
                        .flatten()
                        .map(|(at, _)| *at),
                );
            }
            names.sort_unstable();
            names.dedup();
            let joined = names
                .into_iter()
                .map(|at| {
                    (
                        at,
                        join(
                            into.get_within(at, depth + 1),
                            other.get_within(at, depth + 1),
                        ),
                    )
                })
                .collect();
            if let Some(scope) = into.scopes.get_mut(depth) {
                *scope = joined;
            }
        }
        for (a, b) in into.vars.iter_mut().zip(&other.vars) {
            *a = join(*a, *b);
        }
        for (a, b) in into.funcs.iter_mut().zip(&other.funcs) {
            if a != b {
                let mut ids = self.members(*a);
                ids.extend(self.members(*b));
                ids.sort_unstable();
                ids.dedup();
                *a = self.set(ids);
            }
        }
    }

    fn get(&self, state: &State, name: &str) -> u8 {
        self.names.get(name).map_or(DIRTY, |at| state.get(*at))
    }

    fn put(&self, state: &mut State, name: &str, value: u8) {
        if let Some(slot) = self.names.get(name).and_then(|at| state.slot(*at)) {
            *slot = if *slot & INTEGER != 0 {
                CLEAN | INTEGER
            } else {
                value
            };
        }
    }

    fn children(&mut self, id: Id, state: &mut State) {
        let tree = self.tree;
        for child in tree.children(id) {
            self.visit(child, state);
        }
    }

    fn isolated(&mut self, id: Id, state: &State) {
        let left = self.left.take();
        let returned = self
            .frames
            .last_mut()
            .and_then(|frame| frame.returned.take());
        self.children(id, &mut state.clone());
        self.left = left;
        if let Some(frame) = self.frames.last_mut() {
            frame.returned = returned;
        }
    }

    fn visit(&mut self, id: Id, state: &mut State) {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return;
        }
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
                let value = param_name(param).map_or(DIRTY, |name| self.get(state, name));
                let value = value & VALUE;
                let seen = self.flow.values.entry(id).or_insert(value);
                *seen = join(*seen, value);
                self.children(id, state);
            }
            WordPart::Cmd(_) | WordPart::Proc(_) => self.isolated(id, state),
            _ => self.children(id, state),
        }
    }

    fn arithm(&mut self, id: Id, expr: &'a ArithmExpr, state: &mut State) {
        self.children(id, state);
        let target = match expr {
            ArithmExpr::Binary(expr) if is_assign_op(expr.op) => &expr.x,
            ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => &expr.x,
            _ => return,
        };
        if let ArithmExpr::Word(word) = target
            && let Some(name) = arithm_name(word)
        {
            self.put(state, name, CLEAN);
        }
    }

    fn word_value(&self, word: &'a Word, state: &State) -> u8 {
        let mut value = EMPTY;
        for part in &word.parts {
            value = concat(value, self.part_value(part, state));
            if let WordPart::Lit(lit) = part
                && has_braces(&lit.value)
            {
                return DIRTY;
            }
        }
        value
    }

    fn part_value(&self, part: &'a WordPart, state: &State) -> u8 {
        match part {
            WordPart::Lit(lit) => text_value(&lit.value),
            WordPart::Single(single) => text_value(&single.value),
            WordPart::Double(double) => double.parts.iter().fold(EMPTY, |value, part| {
                concat(value, self.part_value(part, state))
            }),
            WordPart::Param(param) if param.simple() => {
                param_name(param).map_or(DIRTY, |name| self.get(state, name) & VALUE)
            }
            WordPart::Arithm(_) => CLEAN,
            _ => DIRTY,
        }
    }

    fn assigned_value(&self, assign: &'a Assign, state: &State) -> u8 {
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
        if assign.naked {
            return;
        }
        if let Some(name) = assign_name(assign) {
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
                for name in func_names(func) {
                    let set = self.set(vec![id]);
                    if let Some(slot) = self.names.get(name).and_then(|at| state.funcs.get_mut(*at))
                    {
                        *slot = set;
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
                    iter.items.iter().fold(EMPTY, |value, word| {
                        join(
                            value,
                            if literal(word).is_some() {
                                self.word_value(word, state)
                            } else {
                                DIRTY
                            },
                        )
                    })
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
            let mut inner = if complete {
                self.unknown()
            } else {
                state.clone()
            };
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
        let mut result = if complete {
            let mut dead = self.unknown();
            dead.live = false;
            dead
        } else {
            state.clone()
        };
        for other in [out, falling].into_iter().flatten() {
            self.merge(&mut result, other);
        }
        *state = result;
    }

    fn binary(&mut self, id: Id, op: Token, state: &mut State) {
        let sides: Vec<Id> = self.tree.children(id).collect();
        if matches!(op, Token::Or | Token::OrAnd) {
            for side in sides {
                self.visit(side, &mut state.clone());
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

    fn set_flag(&self, state: &mut State, name: &str, flag: u8) {
        if let Some(slot) = self.names.get(name).and_then(|at| state.slot(*at)) {
            *slot = CLEAN | flag;
        }
    }

    fn make_local(&self, state: &mut State, name: &str) {
        if let Some(at) = self.names.get(name).copied()
            && let Some(scope) = state.scopes.last_mut()
            && !scope.iter().any(|(local, _)| *local == at)
        {
            scope.push((at, EMPTY));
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
        let flags: String = decl
            .args
            .iter()
            .filter(|arg| arg.naked)
            .filter_map(|arg| arg.value.as_ref().and_then(literal))
            .filter(|flag| flag.starts_with('-'))
            .collect();
        let variant = decl.variant.value.as_str();
        let local = variant == "local"
            || (matches!(variant, "declare" | "typeset") && !flags.contains('g'));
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
            if let Some(value) = value {
                self.put(state, name, value);
            }
        }
        for name in decl.args.iter().filter_map(assign_name) {
            if flags.contains('i') {
                self.set_flag(state, name, INTEGER);
            }
        }
    }

    fn simple(&mut self, id: Id, cmd: &'a Command, state: &mut State) {
        let Command::Call(call) = cmd else {
            return;
        };
        let name = super::words::command_name(cmd);
        let mut before = Vec::new();
        if !call.args.is_empty() {
            for name in call.assigns.iter().filter_map(assign_name) {
                before.push((name, self.get(state, name)));
            }
        }
        self.children(id, state);
        if let Some(name) = name {
            let set = invoked(&call.args)
                .and_then(|name| self.names.get(name.as_str()))
                .and_then(|at| state.funcs.get(*at))
                .copied()
                .unwrap_or_default();
            if ends(&call.args) || set == 0 {
                self.builtin(&name, &call.args, state);
            } else {
                self.call(set, state);
            }
        }
        for (name, value) in before {
            if let Some(slot) = self.names.get(name).and_then(|at| state.slot(*at)) {
                *slot = value;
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
            "exit" if end == Some("exit") => *state = self.unknown(),
            "return" if end == Some("return") => {
                if let Some(mut frame) = self.frames.pop() {
                    let mut returned = std::mem::replace(state, self.unknown());
                    if let Some(old) = frame.returned.take() {
                        self.merge(&mut returned, old);
                    }
                    frame.returned = Some(returned);
                    self.frames.push(frame);
                } else {
                    let mut left = std::mem::replace(state, self.unknown());
                    if let Some(old) = self.left.take() {
                        self.merge(&mut left, old);
                    }
                    self.left = Some(left);
                }
            }
            "unset" => {
                for name in args.iter().filter_map(plain) {
                    if let Some(slot) = self.names.get(name).and_then(|at| state.funcs.get_mut(*at))
                    {
                        *slot = 0;
                    }
                }
                self.assigning(name, args, state);
            }
            "read" | "mapfile" | "readarray" | "getopts" | "printf" | "wait" => {
                self.assigning(name, args, state);
            }
            _ => {}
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
            "getopts" => targets.extend(words.get(1).copied().flatten()),
            _ => targets.extend(words.iter().flatten().filter(|word| is_name(word)).copied()),
        }
        let value = if name == "unset" { EMPTY } else { DIRTY };
        for target in targets {
            self.put(state, target, value);
        }
    }

    fn call(&mut self, set: u32, state: &mut State) {
        if (!state.live && !self.guessing)
            || self.frames.len() > 60
            || self.frames.iter().any(|frame| frame.func == set)
        {
            return;
        }
        let key = (set, state.clone());
        if let Some(out) = self.memo.get(&key) {
            *state = out.clone();
            return;
        }
        let mut result: Option<State> = None;
        for id in self.members(set) {
            _ = self.flow.called.insert(id);
            self.frames.push(Frame {
                func: set,
                returned: None,
            });
            let mut inner = state.clone();
            inner.scopes.push(Vec::new());
            if let Some(body) = self.body(id) {
                self.visit(body, &mut inner);
            }
            if let Some(returned) = self.frames.pop().and_then(|frame| frame.returned) {
                self.merge(&mut inner, returned);
            }
            inner.scopes.truncate(state.scopes.len());
            match &mut result {
                Some(result) => self.merge(result, inner),
                None => result = Some(inner),
            }
        }
        if let Some(result) = result {
            drop(self.memo.insert(key, result.clone()));
            *state = result;
        }
    }
}

fn is_anything(word: &Word) -> bool {
    matches!(word.parts.as_slice(), [WordPart::Lit(lit)] if lit.value.bytes().all(|b| b == b'*'))
}

fn bare(word: &Word) -> Option<String> {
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

pub(super) fn arithm_name(word: &Word) -> Option<&str> {
    match word.parts.as_slice() {
        [WordPart::Lit(lit)] => Some(lit.value.as_str()),
        [WordPart::Param(param)] if param.naked_index() => param_name(param),
        _ => None,
    }
}
