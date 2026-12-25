/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::OnceCell;
use std::collections::BTreeSet;

use std::collections::HashMap;

use super::Validator;
use super::descriptors::Descriptors;
use super::examples::{Bench, Goal, Miss, Stop};
use super::names::CEL;
use super::rules::Rules;
use super::spots::Spots;
use crate::buf::cel::{Engine, Kind, Meter, Refusal, Type, lossy};
use crate::buf::eval::{Evaluated, Item, Message};
use crate::buf::link::{Found, Linked, Program, Symbol, SymbolKind};
use crate::buf::names::quote;

pub(super) struct Cel<'v, 'a> {
    pub(super) engine: Option<Engine>,
    pub(super) program: &'v Program<'a>,
    pub(super) links: &'v [Option<Linked<'a>>],
    pub(super) file: usize,
    pub(super) evaluated: &'v [Option<Evaluated>],
    pub(super) built: BTreeSet<(usize, usize)>,
    pub(super) found: OnceCell<Descriptors<'v, 'a>>,
}

pub(super) struct Expressions<'e> {
    pub(super) route: &'e [i32],
    pub(super) root: i32,
    pub(super) spots: &'e Spots,
    pub(super) lower: String,
    pub(super) upper: String,
    pub(super) name: String,
    pub(super) plain: bool,
    pub(super) variables: &'e [(&'static str, Option<Type>)],
}

pub(super) struct Rule {
    pub(super) id: String,
    pub(super) message: String,
    pub(super) expression: String,
}

fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

impl Rule {
    pub(super) fn new(program: &Program<'_>, item: &Item) -> Option<Self> {
        let read = |text: Option<&[u8]>| lossy(text.unwrap_or_default());
        match item {
            Item::Text(text) => Some(Self {
                id: String::new(),
                message: String::new(),
                expression: read(Some(text)),
            }),
            Item::Message(message) => {
                let rules = Rules::new(program, message, CEL);
                Some(Self {
                    id: read(rules.text("id")),
                    message: read(rules.text("message")),
                    expression: read(rules.text("expression")),
                })
            }
            _ => None,
        }
    }
}

impl<'v, 'a> Cel<'v, 'a> {
    pub(super) fn descriptors(&self) -> &Descriptors<'v, 'a> {
        self.found
            .get_or_init(|| Descriptors::new(self.program, self.links, &[self.file]))
    }

    fn compile(
        &mut self,
        text: &str,
        variables: &[(&'static str, Option<Type>)],
    ) -> Option<Result<Type, Refusal>> {
        let mut known = vec![("now", Type::simple(Kind::Timestamp))];
        for (name, ty) in variables {
            known.push((name, ty.clone()?));
        }
        self.descriptors();
        let descriptors = self.found.get().filter(|found| !found.partial)?;
        let engine = self.engine.get_or_insert_default();
        engine.with_room(text, |engine| {
            engine
                .compile(text, descriptors, &known)
                .map(|compiled| compiled.ty)
        })
    }
}

fn all_texts(message: &Message, output: &mut String) {
    for item in message.slots.iter().flat_map(|slot| &slot.items) {
        match item {
            Item::Text(text) => output.push_str(&lossy(text)),
            Item::Message(message) => all_texts(message, output),
            _ => {}
        }
    }
}

impl Cel<'_, '_> {
    pub(super) fn build(&mut self, message: Symbol) -> bool {
        let is_fresh = self.built.insert((message.unit, message.at));
        let mut waiting = vec![message];
        while let Some(message) = waiting.pop() {
            let unit = self.program.units.get(message.unit);
            let ty = unit.and_then(|unit| unit.types.get(message.at));
            for at in ty.into_iter().flat_map(|ty| &ty.members) {
                let links = self.links.get(message.unit).and_then(Option::as_ref);
                if let Some(Found::Symbol(symbol)) = links.and_then(|links| links.members.get(*at))
                    && symbol.kind == SymbolKind::Message
                    && self.built.insert((symbol.unit, symbol.at))
                {
                    waiting.push(*symbol);
                }
            }
        }
        is_fresh
    }

    pub(super) fn examples(&mut self, goal: &Goal<'_>) -> Result<Vec<Miss>, Stop> {
        self.descriptors();
        let descriptors = self.found.get().filter(|found| !found.partial);
        let descriptors = descriptors.ok_or(Stop::Unsure)?;
        let mut texts = String::new();
        all_texts(goal.rules, &mut texts);
        let evaluated = self.evaluated;
        let work = |engine: &mut Engine| {
            let mut bench = Bench {
                descriptors,
                evaluated,
                engine,
                meter: Meter::default(),
                fresh: goal.fresh.then_some(goal.typed),
            };
            bench.run(goal)
        };
        let engine = self.engine.get_or_insert_default();
        engine.with_room(&texts, work).unwrap_or(Err(Stop::Unsure))
    }
}

impl Validator<'_, '_> {
    fn expression(&mut self, goal: &Expressions<'_>, index: usize, text: String) {
        let mut route = vec![goal.root];
        route.extend_from_slice(goal.route);
        route.push(i32::try_from(index).unwrap_or(i32::MAX));
        self.push(goal.spots, &route, text);
    }

    fn compiled(&mut self, goal: &Expressions<'_>, index: usize, rule: &Rule, field: &str) {
        let (lower, upper, name) = (&goal.lower, &goal.upper, &goal.name);
        let ty = match self.cel.compile(&rule.expression, goal.variables) {
            Some(Ok(ty)) => ty,
            Some(Err(Refusal::Issues(errors))) => {
                for error in errors {
                    let error = error.strip_prefix("Syntax error: ").unwrap_or(&error);
                    let text = format!("{field} on {lower} fails to compile: {error}");
                    self.expression(goal, index, text);
                }
                return;
            }
            None | Some(Err(Refusal::Unsure)) => {
                self.report.unchecked = true;
                return;
            }
        };
        if ty.accepts(&Type::simple(Kind::Bool)) {
            return;
        }
        if !ty.accepts(&Type::simple(Kind::String)) {
            let shown = ty.show();
            let text = format!(
                "{field} on {lower} evaluates to a {shown}, only string and boolean are allowed."
            );
            self.expression(goal, index, text);
        } else if !rule.message.is_empty() {
            let text = format!(
                "{upper} has a {name} with an expression that evaluates to a string, and also has a message. The message is redundant - since the expression evaluates to a string, its result will be printed instead of the message, so the message should be removed."
            );
            self.expression(goal, index, text);
        }
    }

    pub(super) fn expressions(&mut self, items: &[Item], goal: &Expressions<'_>) {
        let mut ids: Vec<(usize, String)> = Vec::new();
        let field = if goal.plain {
            goal.name.clone()
        } else {
            format!("{}.expression", goal.name)
        };
        for (index, item) in items.iter().enumerate() {
            let Some(rule) = Rule::new(self.program, item) else {
                continue;
            };
            if !rule.id.chars().all(is_plain) {
                let text = format!(
                    "{} has invalid characters for {}.id. IDs must contain only characters a-z, A-Z, 0-9, '.', '_', '-'.",
                    goal.upper, goal.name
                );
                self.expression(goal, index, text);
            }
            if rule.expression.trim().is_empty() {
                let text = format!(
                    "{} has an empty {field}. Expressions should always be specified.",
                    goal.upper
                );
                self.expression(goal, index, text);
            } else {
                self.compiled(goal, index, &rule, &field);
            }
            if !rule.id.is_empty() {
                ids.push((index, rule.id));
            }
        }
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (_, id) in &ids {
            *counts.entry(id).or_default() += 1;
        }
        for (index, id) in &ids {
            if counts.get(id.as_str()).is_some_and(|count| *count > 1) {
                let text = format!(
                    "{}.id ({}) is not unique within {}.",
                    goal.name,
                    quote(id),
                    goal.lower
                );
                self.expression(goal, *index, text);
            }
        }
    }
}
