/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::antlr::Predictor;
use super::ast::{Expr, Node};
use super::checker::{Facts, TypeChecker};
use super::evaluate::Evaluator;
use super::library::Library;
use super::literals::Literals;
use super::parse::parse;
use super::scope::{Provider, Scope};
use super::types::Type;
use super::value::{Answer, Trouble, Value};

pub(in super::super) use super::evaluate::Meter;
use crate::limit::{self, Shared};

const STACK: usize = 64 << 20;
const DEEP: usize = 16;
const LONG: usize = 300;

#[derive(Debug, Default)]
pub(in super::super) struct Engine {
    library: Library,
    predictor: Predictor,
}

pub(in super::super) type Variables<'v> = [(&'v str, Type)];

#[derive(Debug)]
pub(in super::super) struct Compiled {
    expr: Expr,
    facts: Facts,
    pub(in super::super) ty: Type,
}

pub(in super::super) type Bindings<'v> = [(&'v str, Option<Value>)];

fn parts(expr: &Expr) -> Vec<&Expr> {
    match &expr.node {
        Node::Unknown | Node::Constant(_) | Node::Ident(_) => Vec::new(),
        Node::Select { operand, .. } => vec![operand],
        Node::Call { target, args, .. } => target.as_deref().into_iter().chain(args).collect(),
        Node::List(items) => items.iter().collect(),
        Node::Map(entries) => entries
            .iter()
            .flat_map(|entry| [&entry.key, &entry.value])
            .collect(),
        Node::Struct { fields, .. } => fields.iter().map(|field| &field.value).collect(),
        Node::Fold(fold) => vec![
            &fold.range,
            &fold.initial,
            &fold.condition,
            &fold.step,
            &fold.result,
        ],
    }
}

impl Compiled {
    fn evaluator<'e>(
        &'e self,
        provider: &'e dyn Provider,
        variables: &'e Bindings<'e>,
        meter: &'e Meter,
    ) -> Evaluator<'e> {
        Evaluator {
            provider,
            facts: &self.facts,
            variables,
            meter,
            locals: Vec::new(),
        }
    }

    pub(in super::super) fn run(
        &self,
        provider: &dyn Provider,
        variables: &Bindings<'_>,
        meter: &Meter,
    ) -> Answer {
        self.evaluator(provider, variables, meter).run(&self.expr)
    }

    pub(in super::super) fn breaks(
        &self,
        provider: &dyn Provider,
        variables: &Bindings<'_>,
        meter: &Meter,
    ) -> bool {
        let mut waiting = vec![&self.expr];
        while let Some(expr) = waiting.pop() {
            waiting.extend(parts(expr));
            if is_undefined(expr) {
                return true;
            }
            let Node::Call {
                function,
                target,
                args,
            } = &expr.node
            else {
                continue;
            };
            let run = |expr| self.evaluator(provider, variables, meter).run(expr);
            let is_fixed = |expr| !variables.is_empty() || is_constant(expr);
            let broken = match (&**function, target, &**args) {
                ("matches", _, [.., pattern]) if is_fixed(pattern) => match run(pattern) {
                    Ok(Value::Text(pattern)) => {
                        matches!(meter.matches("", &pattern), Err(Trouble::Fault(_)))
                    }
                    _ => false,
                },
                (name, None, [arg]) if is_conversion(name) && is_fixed(arg) => {
                    run(arg).is_ok() && matches!(run(expr), Err(Trouble::Fault(_)))
                }
                _ => false,
            };
            if broken {
                return true;
            }
        }
        false
    }
}

fn is_undefined(expr: &Expr) -> bool {
    let name = |expr: &Expr| match &expr.node {
        Node::Select { field, .. } => Some(Rc::clone(field)),
        Node::Ident(name) => Some(Rc::clone(name)),
        _ => None,
    };
    let Node::Select { operand, field, .. } = &expr.node else {
        return false;
    };
    let is_global = matches!(&operand.node, Node::Select { operand, .. }
        if name(operand).is_some_and(|name| name.trim_start_matches('.') == "google"));
    let is_known = matches!(&**field, "Any" | "Struct") || field.ends_with("Value");
    is_known && is_global && name(operand).is_some_and(|name| *name == *"protobuf")
}

fn is_conversion(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "bytes"
            | "double"
            | "duration"
            | "dyn"
            | "int"
            | "string"
            | "timestamp"
            | "type"
            | "uint"
    )
}

fn is_constant(expr: &Expr) -> bool {
    match &expr.node {
        Node::Constant(_) => true,
        Node::List(items) => items.iter().all(is_constant),
        Node::Map(entries) => entries
            .iter()
            .all(|entry| is_constant(&entry.key) && is_constant(&entry.value)),
        Node::Call {
            function,
            target: None,
            args,
        } => is_conversion(function) && args.len() == 1 && args.iter().all(is_constant),
        _ => false,
    }
}

fn is_deep(text: &str) -> bool {
    let nested = |found: &char| matches!(found, '(' | '[' | '{' | '?');
    text.len() > LONG || text.chars().filter(nested).count() > DEEP
}

#[derive(Debug)]
pub(in super::super) enum Refusal {
    Issues(Vec<String>),
    Unsure,
}

impl Engine {
    pub(in super::super) fn compile(
        &mut self,
        text: &str,
        provider: &dyn Provider,
        variables: &Variables<'_>,
    ) -> Result<Compiled, Refusal> {
        if limit::look() {
            return Err(Refusal::Unsure);
        }
        self.predictor.trim();
        let parsed = parse(text, &mut self.predictor);
        if self.predictor.is_spent() {
            self.predictor = Predictor::default();
            return Err(Refusal::Unsure);
        }
        let parsed = parsed.map_err(Refusal::Issues)?;
        let scope = Scope {
            library: &self.library,
            provider,
            variables,
            catalog: self.library.catalog(variables),
            locals: Vec::new(),
        };
        let mut checker = TypeChecker::new(scope, &parsed.places);
        let ty = checker.run(&parsed.expr);
        if checker.is_cut() || limit::look() {
            return Err(Refusal::Unsure);
        }
        let (mut issues, facts) = (checker.issues, checker.facts);
        if issues.is_empty() {
            Literals {
                facts: &facts,
                places: &parsed.places,
                issues: &mut issues,
            }
            .visit(&parsed.expr);
        }
        if issues.is_empty() {
            Ok(Compiled {
                expr: parsed.expr,
                facts,
                ty,
            })
        } else {
            Err(Refusal::Issues(issues.sorted()))
        }
    }

    pub(in super::super) fn with_room<T: Send>(
        &mut self,
        text: &str,
        work: impl FnOnce(&mut Self) -> T + Send,
    ) -> Option<T> {
        if limit::look() {
            return None;
        }
        if !is_deep(text) {
            return Some(work(self));
        }
        let shared = Shared::here();
        std::thread::scope(|scope| {
            let builder = std::thread::Builder::new().stack_size(STACK);
            let work = rasp_crash::carried(|| shared.run(|| work(&mut Self::default())));
            let thread = builder.spawn_scoped(scope, work);
            let (output, shared) = thread.ok()?.join().ok()?;
            shared.resume();
            Some(output)
        })
    }
}
