/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::OnceCell;

use super::Validator;
use super::descriptors::Descriptors;
use super::names::CEL;
use super::rules::Rules;
use super::spots::Spots;
use crate::buf::cel::{Engine, Kind, Type};
use crate::buf::eval::Item;
use crate::buf::link::{Linked, Program};
use crate::buf::names::quote;

pub(super) struct Cel<'v, 'a> {
    pub(super) engine: Option<Engine>,
    pub(super) program: &'v Program<'a>,
    pub(super) links: &'v [Option<Linked<'a>>],
    pub(super) file: usize,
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

struct Rule {
    id: String,
    message: bool,
    expression: String,
}

fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

impl<'v, 'a> Cel<'v, 'a> {
    pub(super) fn descriptors(&self) -> &Descriptors<'v, 'a> {
        self.found
            .get_or_init(|| Descriptors::new(self.program, self.links, self.file))
    }

    fn compile(
        &mut self,
        text: &str,
        variables: &[(&'static str, Option<Type>)],
    ) -> Option<Result<Type, Vec<String>>> {
        let mut known = vec![("now", Type::simple(Kind::Timestamp))];
        for (name, ty) in variables {
            known.push((name, ty.clone()?));
        }
        self.descriptors();
        let descriptors = self.found.get().filter(|found| !found.partial)?;
        let engine = self.engine.get_or_insert_default();
        engine.with_room(text, |engine| engine.check(text, descriptors, &known))
    }
}

impl Validator<'_, '_> {
    fn rule(&self, item: &Item) -> Option<Rule> {
        let read =
            |text: Option<&[u8]>| String::from_utf8_lossy(text.unwrap_or_default()).into_owned();
        match item {
            Item::Text(text) => Some(Rule {
                id: String::new(),
                message: false,
                expression: read(Some(text)),
            }),
            Item::Message(message) => {
                let rules = Rules::new(self.program, message, CEL);
                Some(Rule {
                    id: read(rules.text("id")),
                    message: rules.text("message").is_some_and(|text| !text.is_empty()),
                    expression: read(rules.text("expression")),
                })
            }
            _ => None,
        }
    }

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
            Some(Err(errors)) => {
                for error in errors {
                    let error = error.strip_prefix("Syntax error: ").unwrap_or(&error);
                    let text = format!("{field} on {lower} fails to compile: {error}");
                    self.expression(goal, index, text);
                }
                return;
            }
            None => {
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
        } else if rule.message {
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
            let Some(rule) = self.rule(item) else {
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
        for (index, id) in &ids {
            if ids.iter().filter(|(_, other)| other == id).count() > 1 {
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
