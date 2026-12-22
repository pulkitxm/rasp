/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::antlr::Predictor;
use super::checker::TypeChecker;
use super::library::Library;
use super::literals::Literals;
use super::parse::parse;
use super::scope::{Provider, Scope};
use super::types::Type;

const STACK: usize = 64 << 20;
const DEEP: usize = 16;
const LONG: usize = 300;

#[derive(Debug, Default)]
pub(in super::super) struct Engine {
    library: Library,
    predictor: Predictor,
}

pub(in super::super) type Variables<'v> = [(&'v str, Type)];

fn is_deep(text: &str) -> bool {
    let nested = |found: &char| matches!(found, '(' | '[' | '{' | '?');
    text.len() > LONG || text.chars().filter(nested).count() > DEEP
}

impl Engine {
    pub(in super::super) fn check(
        &mut self,
        text: &str,
        provider: &dyn Provider,
        variables: &Variables<'_>,
    ) -> Result<Type, Vec<String>> {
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
            Ok(ty)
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
