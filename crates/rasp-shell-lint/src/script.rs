use std::cell::OnceCell;

use rasp_shell::Token;
use rasp_shell::ast::{Assign, Command, ParamExp, Redirect, Stmt, TestExpr, Word, WordPart};

use crate::commands::Call;
use crate::dialect::Dialect;
use crate::directive::Directive;
use crate::events::Events;
use crate::flow::Flow;
use crate::settings::Settings;
use crate::sources::Sourced;
use crate::tree::{Id, Node, Place, Role, Tree};

#[derive(Debug)]
pub struct Script<'a> {
    pub text: &'a str,
    pub name: &'a str,
    pub dialect: Dialect,
    pub settings: &'a Settings,
    pub tree: Tree<'a>,
    pub calls: Vec<Call<'a>>,
    pub directives: &'a [Directive],
    pub sourced: &'a [Sourced],
    pub known_events: OnceCell<Events<'a>>,
    pub known_flow: OnceCell<Option<Flow>>,
    pub known_outline: OnceCell<Outline>,
}

#[derive(Debug, Default)]
pub struct Outline {
    pub arrays: Vec<Id>,
    pub cases: Vec<Id>,
    pub ends: Vec<(usize, Id)>,
}

impl Outline {
    fn of(tree: &Tree<'_>) -> Self {
        let mut outline = Self::default();
        for id in tree.ids() {
            match tree.node(id) {
                Some(Node::Array(_)) => outline.arrays.push(id),
                Some(Node::Command(Command::Case(_))) => outline.cases.push(id),
                Some(Node::Stmt(_)) => outline.ends.push((tree.span(id).1, id)),
                _ => {}
            }
        }
        outline.ends.sort_unstable();
        outline
    }

    pub fn ending(&self, from: usize, to: usize) -> impl Iterator<Item = Id> {
        let first = self.ends.partition_point(|(end, _)| *end < from);
        let ends = self.ends.get(first..).unwrap_or_default().iter();
        ends.take_while(move |(end, _)| *end <= to)
            .map(|(_, id)| *id)
    }
}

impl<'a> Script<'a> {
    #[must_use]
    pub fn events(&self) -> &Events<'a> {
        self.known_events.get_or_init(|| Events::of(self))
    }

    #[must_use]
    pub fn outline(&self) -> &Outline {
        self.known_outline.get_or_init(|| Outline::of(&self.tree))
    }

    #[must_use]
    pub fn flow(&self) -> Option<&Flow> {
        self.known_flow
            .get_or_init(|| self.settings.extended_analysis.then(|| Flow::of(self)))
            .as_ref()
            .filter(|flow| !flow.gave_up())
    }

    #[must_use]
    pub fn span(&self, id: Id) -> (usize, usize) {
        self.tree.span(id)
    }

    #[must_use]
    pub fn source(&self, id: Id) -> &'a str {
        if self.tree.file_of(id) > 0 {
            return "";
        }
        let (start, end) = self.span(id);
        self.text.get(start..end).unwrap_or_default()
    }

    #[must_use]
    pub fn call(&self, id: Id) -> Option<&Call<'a>> {
        let at = self.calls.binary_search_by_key(&id, |call| call.id).ok()?;
        self.calls.get(at)
    }

    pub fn own_calls(&self) -> impl Iterator<Item = &Call<'a>> {
        self.calls
            .iter()
            .take_while(|call| self.tree.file_of(call.id) == 0)
    }

    pub fn named(&self, names: &'static [&'static str]) -> impl Iterator<Item = &Call<'a>> {
        self.own_calls().filter(|call| call.is(names))
    }

    pub fn utilities(&self, names: &'static [&'static str]) -> impl Iterator<Item = &Call<'a>> {
        self.own_calls().filter(|call| call.runs(names))
    }

    pub fn stmts(&self) -> impl Iterator<Item = (Id, &'a Stmt)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Stmt(stmt) => Some((id, stmt)),
            _ => None,
        })
    }

    pub fn commands(&self) -> impl Iterator<Item = (Id, &'a Command)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Command(command) => Some((id, command)),
            _ => None,
        })
    }

    pub fn words(&self) -> impl Iterator<Item = (Id, &'a Word)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Word(word) => Some((id, word)),
            _ => None,
        })
    }

    pub fn parts(&self) -> impl Iterator<Item = (Id, &'a WordPart)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Part(part) => Some((id, part)),
            _ => None,
        })
    }

    pub fn params(&self) -> impl Iterator<Item = (Id, &'a ParamExp)> {
        self.parts().filter_map(|(id, part)| match part {
            WordPart::Param(param) => Some((id, param.as_ref())),
            _ => None,
        })
    }

    pub fn assigns(&self) -> impl Iterator<Item = (Id, &'a Assign)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Assign(assign) => Some((id, assign)),
            _ => None,
        })
    }

    pub fn redirects(&self) -> impl Iterator<Item = (Id, &'a Redirect)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Redirect(redirect) => Some((id, redirect)),
            _ => None,
        })
    }

    pub fn tests(&self) -> impl Iterator<Item = (Id, &'a TestExpr)> {
        self.tree.ids().filter_map(|id| match self.tree.node(id)? {
            Node::Test(expr) => Some((id, expr)),
            _ => None,
        })
    }

    #[must_use]
    pub fn word_of(&self, id: Id) -> Option<&'a Word> {
        match self.tree.node(id)? {
            Node::Word(word) => Some(word),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_quoted(&self, id: Id) -> bool {
        self.tree.role(id) == Role::Quoted
    }

    #[must_use]
    pub fn is_split(&self, id: Id) -> bool {
        let mut at = id;
        loop {
            match self.tree.role(at) {
                Role::Part => {}
                Role::ParamWord(_) if self.tree.role(id) == Role::Part => {}
                role => return self.splits(at, role),
            }
            let Some(parent) = self.tree.parent(at) else {
                return false;
            };
            if matches!(self.tree.role(at), Role::ParamWord(_)) {
                return false;
            }
            at = parent;
        }
    }

    fn splits(&self, word: Id, role: Role) -> bool {
        match role {
            Role::Arg(_) | Role::ForItem | Role::Elem => true,
            Role::Target => self.tree.parent(word).is_some_and(|redirect| {
                !matches!(self.tree.node(redirect), Some(Node::Redirect(redirect)) if redirect.is_hdoc())
            }),
            Role::Value => self.tree.parent(word).is_some_and(|parent| {
                match (self.tree.role(parent), self.tree.node(parent)) {
                    (Role::Elem, _) => true,
                    (Role::DeclArg(_), Some(Node::Assign(assign))) => {
                        assign.naked || self.dialect == Dialect::Sh
                    }
                    _ => false,
                }
            }),
            _ => false,
        }
    }

    #[must_use]
    pub fn enclosing_word(&self, id: Id) -> Option<Id> {
        self.tree
            .with_ancestors(id)
            .take_while(|id| !matches!(self.tree.node(*id), Some(Node::Stmt(_))))
            .find(|id| matches!(self.tree.node(*id), Some(Node::Word(_))))
    }

    #[must_use]
    pub fn function_around(&self, id: Id) -> Option<Id> {
        self.tree
            .ancestors(id)
            .find(|id| self.tree.role(*id) == Role::FunctionBody)
    }

    #[must_use]
    pub fn is_condition(&self, id: Id) -> bool {
        self.tree.with_ancestors(id).any(|id| {
            matches!(
                self.tree.role(id),
                Role::Stmt(Place::Condition | Place::LoopCondition)
            )
        })
    }

    #[must_use]
    pub fn pipeline(&self, stmt: Id) -> Vec<Id> {
        let mut top = stmt;
        while let Some(command) = self.tree.parent(top) {
            if !self.is_pipe(command) {
                break;
            }
            let Some(parent) = self.tree.parent(command) else {
                break;
            };
            top = parent;
        }
        let mut found = Vec::new();
        self.stages(top, &mut found);
        found
    }

    fn stages(&self, stmt: Id, found: &mut Vec<Id>) {
        let command = self
            .tree
            .children(stmt)
            .find(|id| self.tree.role(*id) == Role::Command);
        match command.filter(|id| self.is_pipe(*id)) {
            Some(command) => {
                for side in self.tree.children(command) {
                    self.stages(side, found);
                }
            }
            None => found.push(stmt),
        }
    }

    #[must_use]
    pub fn is_pipe(&self, command: Id) -> bool {
        matches!(self.tree.node(command), Some(Node::Command(Command::Binary(binary)))
            if matches!(binary.op, Token::Or | Token::OrAnd))
    }

    #[must_use]
    pub fn is_negated(&self, stmt: Id) -> bool {
        matches!(self.tree.node(stmt), Some(Node::Stmt(stmt)) if stmt.negated)
    }

    #[must_use]
    pub fn call_of(&self, stmt: Id) -> Option<&Call<'a>> {
        let command = self.tree.children(stmt).next()?;
        self.call(command)
    }
}
