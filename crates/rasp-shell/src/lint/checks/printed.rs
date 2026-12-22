use std::collections::HashMap;

use super::super::flow::func_names;
use super::super::tree::{Id, Tree};
use super::super::words::{literal, param_name};
use super::commands::Cmd;
use super::settled::changes;
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::token::Token;
use crate::walk::Node;

const PRINTED: u8 = 1;
const OTHER: u8 = 2;
const ENTRY: u8 = 4;

struct Status<'t, 'a> {
    tree: &'t Tree<'a>,
    bodies: HashMap<&'a str, Vec<Id>>,
    entered: HashMap<Id, u8>,
    pending: Vec<Id>,
    uses: HashMap<Id, u8>,
    quiet: usize,
    substituted: Option<u8>,
    repeats: HashMap<Id, bool>,
    passes: HashMap<(Id, u8), u8>,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let asked = (0..tree.len()).any(
        |id| matches!(tree.node(id), Node::Part(WordPart::Param(param)) if param_name(param) == Some("?")),
    );
    if !asked {
        return;
    }
    let mut status = Status {
        tree,
        bodies: HashMap::new(),
        entered: HashMap::new(),
        pending: Vec::new(),
        uses: HashMap::new(),
        quiet: 0,
        substituted: None,
        repeats: HashMap::new(),
        passes: HashMap::new(),
    };
    for id in 0..tree.len() {
        if let Node::Command(Command::Func(func)) = tree.node(id) {
            for name in func_names(func) {
                status.bodies.entry(name).or_default().push(id);
            }
            _ = status.entered.insert(id, ENTRY);
            status.pending.push(id);
        }
    }
    _ = status.list(0, ENTRY);
    while let Some(id) = status.pending.pop() {
        let state = status.entered.get(&id).copied().unwrap_or_default();
        for body in tree.children(id) {
            if matches!(tree.node(body), Node::Stmt(_)) {
                _ = status.stmt(body, state);
            }
        }
    }
    let mut found: Vec<Id> = status
        .uses
        .into_iter()
        .filter(|(_, state)| *state == PRINTED)
        .map(|(id, _)| id)
        .collect();
    found.sort_unstable();
    for id in found {
        lint.at(
            2320,
            Severity::Warning,
            id,
            "This `$?` is the status of the `echo` or `printf` before it.",
        );
    }
}

impl Status<'_, '_> {
    fn list(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        let mut state = state;
        for child in tree.children(id) {
            if matches!(tree.node(child), Node::Stmt(_)) {
                state = self.stmt(child, state);
            }
        }
        state
    }

    fn named(&mut self, id: Id, name: &str, state: u8) -> u8 {
        let list = self
            .tree
            .children(id)
            .find(|id| matches!(self.tree.node(*id), Node::List(list) if list == name));
        list.map_or(state, |list| self.list(list, state))
    }

    fn stmt(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        let Node::Stmt(stmt) = tree.node(id) else {
            return state;
        };
        if state == 0 {
            return 0;
        }
        let mut after = state;
        for child in tree.children(id) {
            if matches!(tree.node(child), Node::Redirect(_)) {
                after = self.words(child, after);
            }
        }
        let command = tree
            .children(id)
            .find(|id| matches!(tree.node(*id), Node::Command(_)));
        after = command.map_or(OTHER, |id| self.command(id, after, stmt.redirs.is_empty()));
        if stmt.negated || stmt.background || stmt.coprocess || stmt.disown {
            OTHER
        } else {
            after
        }
    }

    fn words(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        match tree.node(id) {
            Node::Comment(_) => return state,
            Node::Part(WordPart::Param(param))
                if param.simple() && param_name(param) == Some("?") =>
            {
                if self.quiet == 0 {
                    *self.uses.entry(id).or_default() |= state & !ENTRY;
                }
                return state;
            }
            Node::Part(WordPart::Cmd(_)) => {
                let mut after = OTHER;
                for list in tree.children(id) {
                    after = self.list(list, state);
                }
                self.substituted = Some(after);
                return OTHER;
            }
            Node::Part(WordPart::Proc(_)) => {
                for list in tree.children(id) {
                    _ = self.list(list, state);
                }
                return state;
            }
            _ => {}
        }
        let mut state = state;
        for child in tree.children(id) {
            state = self.words(child, state);
        }
        state
    }

    fn command(&mut self, id: Id, state: u8, plain: bool) -> u8 {
        let tree = self.tree;
        let Node::Command(cmd) = tree.node(id) else {
            return state;
        };
        match cmd {
            Command::Call(call) => {
                let state = self.arguments(id, state);
                if call.args.is_empty() {
                    return OTHER;
                }
                self.simple(id, state, plain)
            }
            Command::Decl(_) => {
                _ = self.arguments(id, state);
                OTHER
            }
            Command::If(_) => self.branch(id, state),
            Command::While(_) => {
                _ = self.passes(id, state);
                OTHER
            }
            Command::For(_) => {
                let mut state = state;
                for child in tree.children(id) {
                    if matches!(tree.node(child), Node::List("in" | "expr")) {
                        self.substituted = None;
                        state = self.words(child, state);
                        state = self.substituted.take().unwrap_or(state);
                    }
                }
                state | self.passes(id, state)
            }
            Command::Case(_) => self.case(id, state),
            Command::Block(_) => self.named(id, "block", state),
            Command::Subshell(_) => {
                _ = self.named(id, "subshell", state);
                OTHER
            }
            Command::Binary(binary) => {
                let mut sides = tree.children(id);
                let (Some(left), Some(right)) = (sides.next(), sides.next()) else {
                    return state;
                };
                let first = self.stmt(left, state);
                if matches!(binary.op, Token::Or | Token::OrAnd) {
                    _ = self.stmt(right, state);
                    return OTHER;
                }
                first | self.stmt(right, first)
            }
            Command::Func(_) => OTHER,
            Command::Test(_) | Command::Arithm(_) | Command::Let(_) => {
                _ = self.words(id, state);
                OTHER
            }
            Command::TestDecl(_) => {
                _ = self.list(id, ENTRY);
                OTHER
            }
            _ => {
                _ = self.list(id, state);
                OTHER
            }
        }
    }

    fn passes(&mut self, id: Id, state: u8) -> u8 {
        if let Some(after) = self.passes.get(&(id, state)) {
            return *after;
        }
        let mut after = self.pass(id, state);
        if state | after != state {
            let (tree, bodies) = (self.tree, &self.bodies);
            let repeats = self.repeats.entry(id);
            if *repeats.or_insert_with(|| changes(tree, bodies, id)) {
                after |= self.pass(id, state | after);
            }
        }
        _ = self.passes.insert((id, state), after);
        after
    }

    fn pass(&mut self, id: Id, state: u8) -> u8 {
        let state = self.named(id, "cond", state);
        self.named(id, "do", state)
    }

    fn arguments(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        let called = matches!(tree.node(id), Node::Command(Command::Call(call))
            if !call.args.is_empty());
        let mut state = state;
        for child in tree.children(id) {
            let quiet = matches!(tree.node(child), Node::Assign(assign) if !assign.naked);
            self.quiet += usize::from(quiet);
            let after = self.words(child, state);
            if !(quiet && called) {
                state = after;
            }
            self.quiet -= usize::from(quiet);
        }
        state
    }

    fn simple(&mut self, id: Id, state: u8, plain: bool) -> u8 {
        let cmd = Cmd::new(self.tree, id);
        let Some(name) = cmd.name else {
            return OTHER;
        };
        if let Some(bodies) = self.bodies.get(name.as_str()) {
            let before = bodies.iter().rev().find(|body| **body < id);
            let inside = self
                .tree
                .ancestors(id)
                .any(|id| matches!(self.tree.node(id), Node::Command(Command::Func(_))));
            let after = bodies.first().filter(|_| inside);
            if let Some(body) = before.or(after)
                && !self.tree.within(*body).contains(&id)
            {
                let entered = self.entered.entry(*body).or_default();
                if *entered | state != *entered {
                    *entered |= state;
                    self.pending.push(*body);
                }
            }
        }
        match name.rsplit('/').next().unwrap_or_default() {
            "echo" | "printf" if plain => PRINTED,
            "exit" | "return" => 0,
            _ => OTHER,
        }
    }

    fn branch(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        let state = self.named(id, "cond", state);
        let then = self.named(id, "then", state);
        let Some(els) = tree
            .children(id)
            .find(|id| matches!(tree.node(*id), Node::List("else")))
        else {
            return then | OTHER;
        };
        let chained = tree.children(els).any(|id| {
            matches!(tree.node(id), Node::List("cond"))
                && tree
                    .children(id)
                    .any(|id| matches!(tree.node(id), Node::Stmt(_)))
        });
        then | if chained {
            self.branch(els, state)
        } else {
            self.named(els, "then", state)
        }
    }

    fn case(&mut self, id: Id, state: u8) -> u8 {
        let tree = self.tree;
        let mut state = state;
        let mut found = 0;
        let mut complete = false;
        let mut first = true;
        let mut falling = 0;
        for child in tree.children(id) {
            let Node::CaseItem(item) = tree.node(child) else {
                state = self.words(child, state);
                continue;
            };
            for (pattern, word) in tree.words(child) {
                self.quiet += usize::from(!first);
                state = self.words(pattern, state);
                self.quiet -= usize::from(!first);
                first = false;
                complete |= literal(word).as_deref() == Some("*");
            }
            let after = self.named(child, "list", state | falling);
            if item.op == Token::SemiAnd {
                falling = after;
            } else {
                falling = 0;
                found |= after;
            }
        }
        found |= falling;
        if complete { found } else { found | state }
    }
}
