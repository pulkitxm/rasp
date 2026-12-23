use std::collections::BTreeSet;

use super::flow::{Flow, bare, func_names, is_anything, plain};
use super::own_file;
use super::tree::Tree;
use crate::ast::{CaseClause, Command, File, IfClause, Stmt, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

#[derive(Default)]
struct Endings {
    functions: BTreeSet<String>,
}

pub(super) fn editable(tree: &Tree<'_>, flow: &Flow<'_>, file: &File, length: usize) -> usize {
    let mut end = length;
    for id in 0..tree.len() {
        let node = tree.node(id);
        if own_file::reads(node) {
            return 0;
        }
        match node {
            Node::Part(WordPart::Double(quoted)) if quoted.dollar => return 0,
            Node::Stmt(_) if flow.is_dead(id) => end = end.min(tree.span(id).0),
            _ => {}
        }
    }
    let mut endings = Endings::default();
    let last = file.stmts.iter().find(|stmt| endings.stmt(tree, stmt));
    last.map_or(end, |stmt| end.min(stmt.end().offset() as usize))
}

impl Endings {
    fn list(&mut self, tree: &Tree<'_>, stmts: &[Stmt]) -> bool {
        stmts.iter().any(|stmt| self.stmt(tree, stmt))
    }

    fn stmt(&mut self, tree: &Tree<'_>, stmt: &Stmt) -> bool {
        if stmt.background || stmt.coprocess {
            return false;
        }
        match stmt.cmd.as_ref() {
            Some(Command::Call(call)) => self.call(&call.args),
            Some(Command::Block(block)) => self.list(tree, &block.stmts),
            Some(Command::Time(time)) => {
                time.stmt.as_ref().is_some_and(|stmt| self.stmt(tree, stmt))
            }
            Some(Command::If(clause)) => self.branches(tree, clause),
            Some(Command::Case(clause)) => self.items(tree, clause),
            Some(Command::While(clause)) => self.list(tree, &clause.cond),
            Some(Command::Binary(cmd)) => match cmd.op {
                Token::AndAnd => self.stmt(tree, &cmd.x),
                Token::OrOr => {
                    self.stmt(tree, &cmd.x)
                        || self.never_succeeds(tree, &cmd.x) && self.stmt(tree, &cmd.y)
                }
                _ => self.stmt(tree, &cmd.y),
            },
            Some(Command::Func(func)) => {
                let body = (
                    func.position.offset() as usize,
                    func.body.end().offset() as usize,
                );
                if self.stmt(tree, &func.body) && !tree.text(body).contains("return") {
                    self.functions.extend(func_names(func).map(str::to_owned));
                }
                false
            }
            _ => false,
        }
    }

    fn never_succeeds(&mut self, tree: &Tree<'_>, stmt: &Stmt) -> bool {
        matches!(stmt.cmd.as_ref(), Some(Command::Binary(cmd))
            if cmd.op == Token::AndAnd && self.stmt(tree, &cmd.y))
    }

    fn branches(&mut self, tree: &Tree<'_>, clause: &IfClause) -> bool {
        self.list(tree, &clause.cond)
            || self.list(tree, &clause.then)
                && clause.els.as_ref().is_some_and(|other| {
                    if other.cond.is_empty() {
                        self.list(tree, &other.then)
                    } else {
                        self.branches(tree, other)
                    }
                })
    }

    fn items(&mut self, tree: &Tree<'_>, clause: &CaseClause) -> bool {
        clause
            .items
            .iter()
            .any(|item| item.patterns.iter().any(is_anything))
            && clause.items.iter().all(|item| self.list(tree, &item.stmts))
    }

    fn call(&self, words: &[Word]) -> bool {
        let skip = usize::from(matches!(
            words.first().and_then(plain),
            Some("builtin" | "command")
        ));
        let mut words = words.iter().skip(skip);
        let name = words
            .next()
            .and_then(|word| bare(word).or_else(|| plain(word).map(str::to_owned)));
        name.is_some_and(|name| match name.as_str() {
            "exit" | "return" => true,
            "exec" => words.next().is_some(),
            name => self.functions.contains(name),
        })
    }
}
