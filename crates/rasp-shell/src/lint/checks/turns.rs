use std::collections::{HashMap, HashSet};

use super::super::flow::func_names;
use super::super::tree::{Id, Tree};
use super::super::vars::collect;
use super::super::words::literal;
use crate::ast::{Command, Loop, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) struct Turns<'t, 'a> {
    tree: &'t Tree<'a>,
    assigned: Vec<(Id, String)>,
    places: HashMap<String, Vec<Id>>,
    seen: HashMap<Id, bool>,
}

impl<'t, 'a> Turns<'t, 'a> {
    pub(super) fn new(tree: &'t Tree<'a>) -> Self {
        let vars = collect(tree);
        let mut assigned: Vec<(Id, String)> = vars
            .assigned
            .into_iter()
            .map(|found| (found.at, found.name.into_owned()))
            .collect();
        let mut skipped = HashSet::new();
        for id in 0..tree.len() {
            match tree.node(id) {
                Node::Command(Command::Func(func)) => {
                    assigned.extend(func_names(func).map(|name| (id, format!("{name}()"))));
                }
                Node::Command(Command::Call(call)) => {
                    let mut words = call.args.iter().filter_map(literal);
                    match words.next().as_deref() {
                        Some("unset") => assigned.extend(
                            words
                                .filter(|word| !word.starts_with('-'))
                                .map(|name| (id, format!("{name}-"))),
                        ),
                        Some("getopts") => _ = skipped.insert(id),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        assigned.retain(|(id, _)| {
            !tree
                .ancestors(*id)
                .take(3)
                .chain([*id])
                .any(|id| skipped.contains(&id))
        });
        assigned.sort_unstable();
        let mut places: HashMap<String, Vec<Id>> = HashMap::new();
        for (id, name) in &assigned {
            places.entry(name.clone()).or_default().push(*id);
        }
        Self {
            tree,
            assigned,
            places,
            seen: HashMap::new(),
        }
    }

    pub(super) fn changes(&mut self, id: Id, bodies: &HashMap<&str, Vec<Id>>) -> bool {
        if let Some(changes) = self.seen.get(&id) {
            return *changes;
        }
        let changes = self.look(id, bodies);
        _ = self.seen.insert(id, changes);
        changes
    }

    fn look(&self, id: Id, bodies: &HashMap<&str, Vec<Id>>) -> bool {
        let tree = self.tree;
        let own = self.own(id);
        let inside = self.home(id).is_some();
        let mut visited = HashSet::from([id]);
        let mut open = vec![id];
        while let Some(part) = open.pop() {
            let range = tree.within(part);
            let from = self.assigned.partition_point(|(at, _)| *at < range.start);
            let found = self
                .assigned
                .iter()
                .skip(from)
                .take_while(|(at, _)| *at < range.end)
                .any(|(at, name)| {
                    !own.contains(&name.as_str())
                        && !self.local(part, *at, name)
                        && self.fresh(id, &visited, name)
                        && !self.apart(part, *at)
                });
            if found {
                return true;
            }
            for call in range {
                if let Node::Command(Command::Call(cmd)) = tree.node(call)
                    && let Some(name) = cmd.args.first().and_then(literal)
                    && let Some(funcs) = bodies.get(name.as_str())
                    && let Some(func) = funcs
                        .iter()
                        .rev()
                        .find(|func| **func < id)
                        .or_else(|| funcs.first().filter(|_| inside))
                    && !self.apart(part, call)
                    && visited.insert(*func)
                {
                    open.push(*func);
                }
            }
        }
        false
    }

    fn own(&self, id: Id) -> Vec<&str> {
        let Node::Command(Command::For(cmd)) = self.tree.node(id) else {
            return Vec::new();
        };
        match &cmd.header {
            Loop::Words(iter) => iter
                .names
                .first()
                .map(|name| name.value.as_str())
                .into_iter()
                .collect(),
            Loop::CStyle(header) if header.init.is_some() => {
                let first = self
                    .tree
                    .children(id)
                    .find(|id| matches!(self.tree.node(*id), Node::List("expr")));
                let range = first.map_or(0..0, |first| self.tree.within(first));
                self.assigned
                    .iter()
                    .filter(|(at, _)| range.contains(at))
                    .map(|(_, name)| name.as_str())
                    .collect()
            }
            Loop::CStyle(_) => Vec::new(),
        }
    }

    fn fresh(&self, id: Id, visited: &HashSet<Id>, name: &str) -> bool {
        let tree = self.tree;
        let home = self.home(id);
        let places = self.places.get(name).map_or(&[][..], Vec::as_slice);
        places
            .iter()
            .take_while(|at| **at < id)
            .filter(|at| self.home(**at).is_none_or(|func| Some(func) == home))
            .all(|at| visited.iter().any(|func| tree.within(*func).contains(at)))
    }

    fn home(&self, id: Id) -> Option<Id> {
        self.tree
            .ancestors(id)
            .find(|id| matches!(self.tree.node(*id), Node::Command(Command::Func(_))))
    }

    fn local(&self, part: Id, at: Id, name: &str) -> bool {
        let tree = self.tree;
        if !matches!(tree.node(part), Node::Command(Command::Func(_))) {
            return false;
        }
        let places = self.places.get(name).map_or(&[][..], Vec::as_slice);
        places
            .iter()
            .filter(|place| **place <= at && tree.within(part).contains(place))
            .any(|place| {
                tree.parent(*place).into_iter().chain([*place]).any(|id| {
                    matches!(
                        tree.node(id),
                        Node::Command(Command::Decl(decl))
                            if matches!(decl.variant.value.as_str(), "local" | "declare" | "typeset")
                    )
                })
            })
    }

    fn apart(&self, part: Id, at: Id) -> bool {
        let tree = self.tree;
        tree.ancestors(at)
            .chain([at])
            .filter(|id| *id > part)
            .any(|id| match tree.node(id) {
                Node::Stmt(stmt) => stmt.background,
                Node::Command(Command::Subshell(_))
                | Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)) => true,
                Node::Command(Command::Func(_)) => id != at,
                Node::Command(Command::Binary(cmd)) => matches!(cmd.op, Token::Or | Token::OrAnd),
                _ => false,
            })
    }
}
