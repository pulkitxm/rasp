/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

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

    pub(in super::super) fn has_bad_pattern(
        &self,
        provider: &dyn Provider,
        variables: &Bindings<'_>,
        meter: &Meter,
    ) -> bool {
        let mut waiting = vec![&self.expr];
        while let Some(expr) = waiting.pop() {
            if let Node::Call { function, args, .. } = &expr.node
                && **function == *"matches"
                && let Some(Ok(Value::Text(pattern))) = args
                    .last()
                    .map(|pattern| self.evaluator(provider, variables, meter).run(pattern))
                && matches!(meter.matches("", &pattern), Err(Trouble::Fault(_)))
            {
                return true;
            }
            waiting.extend(parts(expr));
        }
        false
    }
}

fn is_deep(text: &str) -> bool {
    let nested = |found: &char| matches!(found, '(' | '[' | '{' | '?');
    text.len() > LONG || text.chars().filter(nested).count() > DEEP
}

impl Engine {
    pub(in super::super) fn compile(
        &mut self,
        text: &str,
        provider: &dyn Provider,
        variables: &Variables<'_>,
    ) -> Result<Compiled, Vec<String>> {
        self.predictor.trim();
        let parsed = parse(text, &mut self.predictor)?;
        let scope = Scope {
            library: &self.library,
            provider,
            variables,
            catalog: self.library.catalog(variables),
            locals: Vec::new(),
        };
        let mut checker = TypeChecker::new(scope, &parsed.places);
        let ty = checker.run(&parsed.expr);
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
            Err(issues.sorted())
        }
    }

    pub(in super::super) fn with_room<T: Send>(
        &mut self,
        text: &str,
        work: impl FnOnce(&mut Self) -> T + Send,
    ) -> Option<T> {
        if !is_deep(text) {
            return Some(work(self));
        }
        std::thread::scope(|scope| {
            let builder = std::thread::Builder::new().stack_size(STACK);
            let thread = builder.spawn_scoped(scope, || work(&mut Self::default()));
            thread.ok()?.join().ok()
        })
    }
}
