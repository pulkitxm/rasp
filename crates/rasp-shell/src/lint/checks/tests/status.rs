use std::collections::{HashMap, HashSet};

use super::alias::command_span;
use super::cond::source;
use super::flow::{CallSite, Function, Graph, Live, Point, Program};
use super::words::arguments;
use super::{Lint, Severity};
use crate::ast::{CaseClause, Command, Stmt, WordPart};
use crate::lint::checks::printed::after_output;
use crate::lint::flow::plain;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{is_name, literal, param_name};
use crate::token::Token;
use crate::walk::Node;

const MAX_TESTS: usize = 64;

#[derive(Clone, Default)]
struct Origin {
    tests: Vec<Point>,
    other: bool,
}

impl Origin {
    const fn other() -> Self {
        Self {
            tests: Vec::new(),
            other: true,
        }
    }

    fn join(mut self, from: &Self) -> Self {
        self.other = self.other || from.other;
        for test in &from.tests {
            if self.tests.len() < MAX_TESTS && !self.tests.contains(test) {
                self.tests.push(*test);
            }
        }
        self
    }
}

struct Scope {
    back: Option<Point>,
    exit: Option<Point>,
    function: Option<usize>,
}

struct Use {
    id: Id,
    at: Point,
    tests: Vec<Point>,
    assigned: bool,
}

struct Call<'a> {
    id: Id,
    function: Option<usize>,
    at: Point,
    name: &'a str,
    exit: Option<Point>,
    status: Origin,
    known: Option<Vec<usize>>,
}

struct Early<'a> {
    id: Id,
    name: &'a str,
    at: Point,
}

struct Status<'t, 'a> {
    first: HashMap<&'a str, Option<Point>>,
    early: Vec<Early<'a>>,
    tree: &'t Tree<'a>,
    keeps_last: bool,
    graph: Graph,
    at: Point,
    scope: Scope,
    assigned: bool,
    uses: Vec<Use>,
    printed: HashMap<Id, Point>,
    finish: Point,
    asked: usize,
    asking: HashSet<Point>,
    functions: Vec<Function>,
    places: Vec<Option<Id>>,
    names: HashMap<&'a str, Vec<usize>>,
    local: Vec<(&'a str, usize)>,
    calls: Vec<Call<'a>>,
    starts: Vec<Point>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let defined = (0..tree.len()).filter_map(|id| match tree.node(id) {
        Node::Command(Command::Func(cmd)) => cmd.names.first(),
        _ => None,
    });
    let mut status = Status {
        first: defined.map(|name| (name.value.as_str(), None)).collect(),
        early: Vec::new(),
        tree: lint.tree,
        keeps_last: lint.shell == Shell::Ksh,
        graph: Graph::new(),
        at: 0,
        scope: Scope {
            back: Some(Graph::EXIT),
            exit: Some(Graph::EXIT),
            function: None,
        },
        assigned: false,
        uses: Vec::new(),
        printed: after_output(tree).into_iter().map(|id| (id, 0)).collect(),
        finish: 0,
        asked: 0,
        asking: HashSet::new(),
        functions: Vec::new(),
        places: Vec::new(),
        names: HashMap::new(),
        local: Vec::new(),
        calls: Vec::new(),
        starts: Vec::new(),
    };
    status.at = status.graph.point();
    status.finish = status.graph.point();
    status.scope.back = Some(status.finish);
    status.starts.push(status.at);
    drop(status.children(0, Origin::other()));
    let (early, found, printed) = status.report();
    for id in early {
        lint.span(
            2218,
            Severity::Error,
            command_span(tree, id),
            "This function is defined only later in the script.",
        );
    }
    for id in printed {
        lint.at(
            2320,
            Severity::Warning,
            id,
            "This `$?` is the status of the `echo` or `printf` before it.",
        );
    }
    for id in found {
        lint.at(
            2319,
            Severity::Warning,
            id,
            "This `$?` is the result of a test, not of the command before it. Save the status in a variable first.",
        );
    }
}

impl<'a> Status<'_, 'a> {
    fn report(mut self) -> (Vec<Id>, Vec<Id>, Vec<Id>) {
        if self.uses.is_empty() && self.early.is_empty() && self.printed.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        self.graph.edge(self.at, self.finish);
        self.graph.edge(self.finish, Graph::EXIT);
        for index in self.names.values().flatten() {
            if let Some(function) = self.functions.get_mut(*index) {
                function.kept = true;
            }
        }
        let mut callers: HashMap<Point, Vec<Origin>> = HashMap::new();
        let mut calls = Vec::new();
        for call in std::mem::take(&mut self.calls) {
            let functions = call
                .known
                .or_else(|| self.names.get(call.name).cloned())
                .unwrap_or_default();
            for index in &functions {
                if let Some(function) = self.functions.get(*index) {
                    let states = callers.entry(function.entry).or_default();
                    states.push(call.status.clone());
                }
            }
            if !functions.is_empty() {
                let sure = functions.iter().any(|index| {
                    Some(*index) != call.function
                        && self
                            .places
                            .get(*index)
                            .copied()
                            .flatten()
                            .is_none_or(|place| {
                                self.tree.ancestors(call.id).any(|outer| outer == place)
                            })
                });
                calls.push(CallSite {
                    maybe: !sure,
                    at: call.at,
                    functions,
                    exit: call.exit,
                });
            }
        }
        let order = self.graph.order();
        let early = self
            .early
            .iter()
            .filter(|call| {
                self.first
                    .get(call.name)
                    .copied()
                    .flatten()
                    .is_some_and(|at| order.always_reaches(call.at, at))
            })
            .map(|call| call.id)
            .collect();
        let program = Program {
            graph: &self.graph,
            functions: &self.functions,
            calls: &calls,
            end: self.finish,
        };
        let live = Live::new(program, &self.starts);
        let entries: HashSet<Point> = self.functions.iter().map(|each| each.entry).collect();
        let found = self
            .uses
            .iter()
            .filter(|found| live.reaches(found.at))
            .filter(|found| {
                let tests = outside(&found.tests, &entries, &callers);
                tests
                    .iter()
                    .any(|test| !order.always_reaches(*test, found.at))
                    && (!found.assigned || tests.iter().any(|test| self.asking.contains(test)))
            })
            .map(|found| found.id)
            .collect();
        let mut printed: Vec<Id> = self
            .printed
            .iter()
            .filter(|(_, at)| live.reaches(**at))
            .map(|(id, _)| *id)
            .collect();
        printed.sort_unstable();
        (early, found, printed)
    }

    fn define(&mut self, id: Id, name: Option<&'a str>) {
        let before = self.step();
        if let Some(first) = name.and_then(|name| self.first.get_mut(name)) {
            _ = first.get_or_insert(before);
        }
        let entry = self.graph.point();
        let back = self.graph.point();
        let exit = self.graph.point();
        self.graph.edge(back, Graph::EXIT);
        self.graph.edge(exit, Graph::EXIT);
        let mut status = Origin::other();
        let mut function = None;
        if let Some(name) = name {
            function = Some(self.functions.len());
            status = Origin {
                tests: vec![entry],
                other: false,
            };
            self.functions.push(Function {
                entry,
                back,
                exit,
                owner: self.scope.function,
                kept: false,
            });
            self.declare(id, name);
        } else {
            self.starts.push(entry);
        }
        let scope = Scope {
            back: Some(back),
            exit: Some(exit),
            function,
        };
        let outer = std::mem::replace(&mut self.scope, scope);
        self.at = entry;
        drop(self.children(id, status));
        self.graph.edge(self.at, back);
        self.scope = outer;
        self.at = before;
    }

    fn declare(&mut self, id: Id, name: &'a str) {
        let tree = self.tree;
        let place = tree
            .ancestors(id)
            .find(|id| !matches!(tree.node(*id), Node::Stmt(_)));
        let index = self.places.len();
        self.places.push(place);
        let places = &self.places;
        let known = self.names.entry(name).or_default();
        known.retain(|old| places.get(*old).copied().flatten() != place);
        if known.len() < MAX_TESTS {
            known.push(index);
        }
        self.local.push((name, index));
    }

    fn forget(&mut self, count: usize) {
        for (name, index) in self.local.split_off(count) {
            if let Some(known) = self.names.get_mut(name) {
                known.retain(|known| *known != index);
            }
        }
    }

    fn enter(&mut self) -> Point {
        let before = self.at;
        self.at = self.graph.point();
        self.graph.enter(before, self.at);
        before
    }

    fn within(&mut self, exit: Option<Point>, body: impl FnOnce(&mut Self)) {
        let count = self.local.len();
        let scope = Scope {
            back: exit,
            exit,
            function: self.scope.function,
        };
        let outer = std::mem::replace(&mut self.scope, scope);
        body(self);
        self.forget(count);
        self.scope = outer;
    }

    fn forked(&mut self, id: Id, status: Origin) {
        let before = self.enter();
        self.within(None, |status_of| drop(status_of.visit(id, status)));
        self.at = before;
    }

    fn subshell(&mut self, id: Id, status: Origin) {
        _ = self.enter();
        let exit = self.graph.point();
        self.within(Some(exit), |status_of| {
            drop(status_of.children(id, status));
            status_of.graph.edge(status_of.at, exit);
        });
        self.at = exit;
    }

    fn step(&mut self) -> Point {
        let next = self.graph.point();
        self.graph.edge(self.at, next);
        self.at = next;
        next
    }

    fn jump(&mut self, to: Option<Point>) -> Origin {
        if let Some(to) = to {
            self.graph.edge(self.at, to);
        }
        self.at = self.graph.point();
        Origin::default()
    }

    fn children(&mut self, id: Id, status: Origin) -> Origin {
        let children: Vec<Id> = self.tree.children(id).collect();
        self.all(&children, status)
    }

    fn all(&mut self, ids: &[Id], status: Origin) -> Origin {
        ids.iter()
            .fold(status, |status, id| self.visit(*id, status))
    }

    fn visit(&mut self, id: Id, status: Origin) -> Origin {
        match self.tree.node(id) {
            Node::Comment(_) | Node::Lit(_) => status,
            Node::Part(WordPart::Param(param)) => {
                if self.printed.contains_key(&id) {
                    let at = self.step();
                    _ = self.printed.insert(id, at);
                }
                if param_name(param) == Some("?") && !status.other && !status.tests.is_empty() {
                    let at = self.step();
                    self.uses.push(Use {
                        id,
                        at,
                        tests: status.tests.clone(),
                        assigned: self.assigned,
                    });
                }
                self.asked += usize::from(param_name(param) == Some("?"));
                self.children(id, status)
            }
            Node::Part(WordPart::Cmd(_)) => {
                self.subshell(id, status);
                Origin::other()
            }
            Node::Part(WordPart::Proc(_)) => {
                let children: Vec<Id> = self.tree.children(id).collect();
                for id in children {
                    self.forked(id, status.clone());
                }
                status
            }
            Node::Assign(_) => {
                let outer = std::mem::replace(&mut self.assigned, true);
                drop(self.children(id, status.clone()));
                self.assigned = outer;
                status
            }
            Node::Stmt(stmt) if stmt.background || stmt.coprocess => {
                let before = self.enter();
                self.within(None, |status_of| {
                    drop(status_of.stmt(id, stmt, status));
                });
                self.at = before;
                Origin::other()
            }
            Node::Stmt(stmt) => self.stmt(id, stmt, status),
            Node::Command(cmd) => self.command(id, cmd, status),
            _ => self.children(id, status),
        }
    }

    fn stmt(&mut self, id: Id, stmt: &Stmt, status: Origin) -> Origin {
        let (commands, redirects): (Vec<Id>, Vec<Id>) = self
            .tree
            .children(id)
            .partition(|id| matches!(self.tree.node(*id), Node::Command(_)));
        for id in redirects {
            drop(self.visit(id, status.clone()));
        }
        if commands.is_empty() {
            return Origin::other();
        }
        let result = self.all(&commands, status);
        if stmt.negated && !result.tests.is_empty() {
            Origin::other()
        } else {
            result
        }
    }

    fn command(&mut self, id: Id, cmd: &'a Command, status: Origin) -> Origin {
        let children: Vec<Id> = self.tree.children(id).collect();
        match cmd {
            Command::Call(_) => self.call(id, &children, status),
            Command::Test(_) => {
                let asked = self.asked;
                drop(self.all(&children, status));
                self.test(asked)
            }
            Command::Binary(cmd) => {
                if !matches!(cmd.op, Token::AndAnd | Token::OrOr) {
                    let last = children.last().copied().filter(|_| self.keeps_last);
                    for id in children {
                        if Some(id) == last {
                            drop(self.visit(id, status.clone()));
                        } else {
                            self.forked(id, status.clone());
                        }
                    }
                    return Origin::other();
                }
                let [left, right] = children.as_slice() else {
                    return Origin::other();
                };
                let first = self.visit(*left, status);
                let after = self.graph.point();
                self.graph.edge(self.at, after);
                _ = self.step();
                let second = self.visit(*right, first.clone());
                self.graph.edge(self.at, after);
                self.at = after;
                first.join(&second)
            }
            Command::Block(_) | Command::Time(_) => self.all(&children, status),
            Command::Subshell(_) => {
                self.subshell(id, status);
                Origin::other()
            }
            Command::If(_) => {
                let after = self.graph.point();
                let result = self.branches(&children, status, after);
                self.at = after;
                result
            }
            Command::While(_) | Command::For(_) => {
                self.repeat(&children, status, matches!(cmd, Command::While(_)));
                Origin::other()
            }
            Command::Case(cmd) => {
                self.case(cmd, &children, status);
                Origin::other()
            }
            Command::Coproc(_) => {
                for id in children {
                    self.forked(id, status.clone());
                }
                Origin::other()
            }
            Command::Func(cmd) => {
                let name = cmd.names.first().map_or("", |name| name.value.as_str());
                if is_piped(&cmd.body) {
                    let before = self.enter();
                    self.within(None, |status_of| status_of.define(id, Some(name)));
                    self.at = before;
                } else {
                    self.define(id, Some(name));
                }
                Origin::other()
            }
            Command::TestDecl(_) => {
                self.define(id, None);
                Origin::other()
            }
            _ => {
                drop(self.all(&children, status));
                Origin::other()
            }
        }
    }

    fn test(&mut self, asked: usize) -> Origin {
        let at = self.step();
        if self.asked > asked {
            _ = self.asking.insert(at);
        }
        Origin {
            tests: vec![at],
            other: false,
        }
    }

    fn call(&mut self, id: Id, children: &[Id], status: Origin) -> Origin {
        let asked = self.asked;
        drop(self.all(children, status.clone()));
        let tree = self.tree;
        if let Some((name, None)) = tree
            .words(id)
            .next()
            .and_then(|(_, word)| literal(word))
            .and_then(|name| self.first.get_key_value(name.as_ref()))
        {
            let name = *name;
            let at = self.step();
            self.early.push(Early { id, name, at });
        }
        let mut words = tree.words(id).map(|(id, _)| source(tree, id));
        let mut first = words.next().unwrap_or_default();
        if first == "[" || arguments(tree, id).0.as_deref() == Some("test") {
            return self.test(asked);
        }
        let mut second = false;
        if matches!(first, "builtin" | "command") {
            second = first == "command";
            first = words.next().unwrap_or_default();
        }
        let name = first.strip_prefix('\\').unwrap_or(first);
        match name {
            "exit" if !second => return self.jump(self.scope.exit),
            "return" if !second => return self.jump(self.scope.back),
            _ => {}
        }
        if is_name(name) || name.contains(['-', '.', ':']) {
            let at = self.step();
            let known = self
                .scope
                .function
                .is_none()
                .then(|| self.names.get(name).cloned().unwrap_or_default());
            if known.as_ref().is_none_or(|known| !known.is_empty()) {
                self.calls.push(Call {
                    id,
                    function: self.scope.function,
                    at,
                    name,
                    exit: self.scope.exit,
                    status,
                    known,
                });
                _ = self.step();
            }
        }
        Origin::other()
    }

    fn repeat(&mut self, children: &[Id], status: Origin, cond: bool) {
        let (head, body) = match children.split_last() {
            Some((body, head)) => (head, *body),
            None => return,
        };
        let after = self.graph.point();
        let mut status = status;
        if !cond {
            status = self.all(head, status);
        }
        let start = self.step();
        if cond {
            status = self.all(head, status);
        }
        self.graph.edge(self.at, after);
        _ = self.step();
        drop(self.visit(body, status));
        self.graph.edge(self.at, start);
        self.at = after;
    }

    fn case(&mut self, cmd: &CaseClause, children: &[Id], status: Origin) {
        let (items, word): (Vec<Id>, Vec<Id>) = children
            .iter()
            .partition(|id| matches!(self.tree.node(**id), Node::CaseItem(_)));
        let status = self.all(&word, status);
        let after = self.graph.point();
        let start = self.step();
        let mut falls = None;
        for (id, item) in items.iter().zip(&cmd.items) {
            self.at = start;
            let at = self.step();
            if let Some(from) = falls.take() {
                self.graph.edge(from, at);
            }
            drop(self.visit(*id, status.clone()));
            if matches!(item.op, Token::SemiAnd | Token::DblSemiAnd) {
                falls = Some(self.at);
            }
            if item.op != Token::SemiAnd {
                self.graph.edge(self.at, after);
            }
        }
        let default = cmd
            .items
            .iter()
            .flat_map(|item| &item.patterns)
            .any(|pattern| plain(pattern) == Some("*"));
        if !default {
            self.graph.edge(start, after);
        }
        self.at = after;
    }

    fn branches(&mut self, children: &[Id], status: Origin, after: Point) -> Origin {
        let mut state = status;
        let mut result = Origin::default();
        let mut complete = true;
        let mut otherwise = self.at;
        for id in children {
            match self.tree.node(*id) {
                Node::List("cond") if self.tree.children(*id).next().is_some() => {
                    state = self.visit(*id, state);
                    complete = false;
                    otherwise = self.at;
                }
                Node::List("then") => {
                    self.at = otherwise;
                    _ = self.step();
                    let inner = self.visit(*id, state.clone());
                    result = result.join(&inner);
                    self.graph.edge(self.at, after);
                }
                Node::List("else") => {
                    self.at = otherwise;
                    _ = self.step();
                    let inner: Vec<Id> = self.tree.children(*id).collect();
                    let inner = self.branches(&inner, state.clone(), after);
                    result = result.join(&inner);
                    complete = true;
                }
                _ => {}
            }
        }
        if complete {
            result
        } else {
            self.graph.edge(otherwise, after);
            result.join(&Origin::other())
        }
    }
}

fn outside(
    tests: &[Point],
    entries: &HashSet<Point>,
    callers: &HashMap<Point, Vec<Origin>>,
) -> Vec<Point> {
    let mut seen = HashSet::new();
    let mut stack = tests.to_vec();
    let mut found = Vec::new();
    while let Some(test) = stack.pop() {
        if seen.len() > MAX_TESTS || !seen.insert(test) {
            continue;
        }
        if !entries.contains(&test) {
            found.push(test);
            continue;
        }
        let states = callers.get(&test).map_or(&[][..], Vec::as_slice);
        if states.is_empty() || states.iter().any(|state| state.other) {
            return Vec::new();
        }
        stack.extend(states.iter().flat_map(|state| &state.tests));
    }
    found
}

fn is_piped(body: &Stmt) -> bool {
    let mut body = body;
    let mut piped = false;
    while let Some(Command::Binary(cmd)) = &body.cmd {
        piped = !matches!(cmd.op, Token::AndAnd | Token::OrOr);
        body = &cmd.x;
    }
    piped
}
