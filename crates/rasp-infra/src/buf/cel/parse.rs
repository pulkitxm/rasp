/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::antlr::{Predictor, Syntax};
use super::ast::{Expr, Issues, Places};
use super::build::Builder;
use super::grammar::Grammar;
use super::token::Tokens;

const MAX_POINTS: usize = 100_000;
const MAX_NODES: usize = 100_000;
const TOO_DEEP: &str = "max recursion depth exceeded";

#[derive(Debug)]
pub(super) struct Parsed {
    pub(super) expr: Expr,
    pub(super) places: Places,
}

fn literal_hint(message: &str) -> Option<String> {
    let start = message.find("no viable alternative at input '.")?;
    let rest = message
        .get(start..)?
        .strip_prefix("no viable alternative at input '.")?;
    let word = ["true", "false", "null"].into_iter().find(|word| {
        rest.strip_prefix(word)
            .is_some_and(|rest| rest.starts_with('\''))
    })?;
    Some(format!("mismatched input '{word}' expecting IDENTIFIER"))
}

fn add_all(issues: &mut Issues, errors: Vec<Syntax>) {
    for Syntax { at, message } in errors {
        issues.add(Some(at), literal_hint(&message).unwrap_or(message));
    }
}

pub(super) fn parse(text: &str, predictor: &mut Predictor) -> Result<Parsed, Vec<String>> {
    let chars: Rc<[char]> = text.chars().collect();
    let mut builder = Builder::default();
    if chars.len() > MAX_POINTS {
        let size = chars.len();
        return Err(vec![format!(
            "expression code point size exceeds limit: size: {size}, limit {MAX_POINTS}"
        )]);
    }
    let mut grammar = Grammar::new(Tokens::new(chars), predictor);
    let tree = grammar.start();
    add_all(
        &mut builder.issues,
        std::mem::take(&mut grammar.base.input.errors),
    );
    let expr = match tree {
        Ok(tree) => builder.tree(&tree).map_err(|_| Some(TOO_DEEP.to_owned())),
        Err(stop) => Err(stop.message()),
    };
    match expr {
        Ok(expr) if builder.issues.is_empty() => {
            let count = builder.places.count();
            if count > MAX_NODES {
                return Err(vec![format!(
                    "expression node count exceeds limit: count {count}, limit {MAX_NODES}"
                )]);
            }
            return Ok(Parsed {
                expr,
                places: builder.places,
            });
        }
        Ok(_) => {}
        Err(message) => {
            if let Some(message) = message {
                builder.issues.add(None, message);
            }
        }
    }
    Err(builder.issues.sorted())
}
