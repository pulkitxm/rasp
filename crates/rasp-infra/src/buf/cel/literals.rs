/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::ast::{Constant, Expr, Id, Issues, Node, Places};
use super::checker::Facts;
use super::time::{MAX_SECONDS, MIN_SECONDS, duration, timestamp};
use super::types::{Kind, Type};
use crate::buf::pattern;

const MAX_PRECISION: u64 = 100;

pub(super) struct Literals<'l> {
    pub(super) facts: &'l Facts,
    pub(super) places: &'l Places,
    pub(super) issues: &'l mut Issues,
}

struct Problem {
    id: Option<Id>,
    message: String,
}

fn problem(message: impl Into<String>) -> Problem {
    Problem {
        id: None,
        message: message.into(),
    }
}

pub(super) fn precision(text: &[u8]) -> Result<usize, String> {
    let Some(rest) = text.strip_prefix(b".") else {
        return Ok(0);
    };
    let size = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if size == rest.len() {
        return Err("could not find end of precision specifier".to_owned());
    }
    let digits: String = rest.iter().take(size).copied().map(char::from).collect();
    let failure = |what: &str| {
        let quoted = crate::buf::names::quote(&digits);
        format!(
            "error while converting precision to integer: strconv.Atoi: parsing {quoted}: {what}"
        )
    };
    if digits.is_empty() {
        return Err(failure("invalid syntax"));
    }
    match digits
        .parse::<i64>()
        .ok()
        .and_then(|value| u64::try_from(value).ok())
    {
        None => Err(failure("value out of range")),
        Some(value) if value > MAX_PRECISION => Err(format!(
            "precision {value} exceeds maximum allowed precision {MAX_PRECISION}"
        )),
        Some(_) => Ok(size + 1),
    }
}

const NUMBERS: &[Kind] = &[Kind::Int, Kind::Uint, Kind::Double];
const TEXTS: &[Kind] = &[
    Kind::List,
    Kind::Map,
    Kind::Int,
    Kind::Uint,
    Kind::Double,
    Kind::Bool,
    Kind::String,
    Kind::Timestamp,
    Kind::Bytes,
    Kind::Duration,
    Kind::Type,
    Kind::Null,
];

pub(super) fn clause(byte: u8) -> Option<(&'static [Kind], &'static str)> {
    Some(match byte {
        b's' => (
            TEXTS,
            "string clause can only be used on strings, bools, bytes, ints, doubles, maps, lists, types, durations, and timestamps",
        ),
        b'd' => (
            NUMBERS,
            "decimal clause can only be used on ints, uints, and doubles",
        ),
        b'f' => (
            NUMBERS,
            "fixed-point clause can only be used on ints, uints, and doubles",
        ),
        b'e' => (
            NUMBERS,
            "scientific clause can only be used on ints, uints, and doubles",
        ),
        b'b' => (
            &[Kind::Bool, Kind::Int, Kind::Uint],
            "only ints, uints, and bools can be formatted as binary",
        ),
        b'x' | b'X' => (
            &[Kind::Int, Kind::Uint, Kind::String, Kind::Bytes],
            "only ints, uints, bytes, and strings can be formatted as hex",
        ),
        b'o' => (
            &[Kind::Int, Kind::Uint],
            "octal clause can only be used on ints and uints",
        ),
        _ => return None,
    })
}

impl Literals<'_> {
    fn type_of(&self, id: Id) -> Type {
        self.facts
            .types
            .get(&id)
            .cloned()
            .unwrap_or_else(|| Type::simple(Kind::Dyn))
    }

    fn fits(&self, id: Id, kinds: &[Kind]) -> bool {
        let kind = self.type_of(id).kind();
        kind == Kind::Dyn || kinds.contains(&kind)
    }

    fn first_bad(&self, expr: &Expr) -> Option<Id> {
        if !self.fits(expr.id, TEXTS) {
            return Some(expr.id);
        }
        match &expr.node {
            Node::List(items) => items.iter().find_map(|item| self.first_bad(item)),
            Node::Map(entries) => entries.iter().find_map(|entry| {
                self.first_bad(&entry.key)
                    .or_else(|| self.first_bad(&entry.value))
            }),
            _ => None,
        }
    }

    fn argument(&self, text: &[u8], arg: &Expr) -> Result<usize, Problem> {
        let start = "could not parse formatting clause";
        let size = precision(text).map_err(|message| {
            problem(format!("{start}: error while parsing precision: {message}"))
        })?;
        let byte = text.get(size).copied().unwrap_or_default();
        let Some((kinds, message)) = clause(byte) else {
            let shown = char::from(byte);
            return Err(problem(format!(
                "{start}: unrecognized formatting clause \"{shown}\""
            )));
        };
        let bad = if byte == b's' {
            self.first_bad(arg)
        } else {
            (!self.fits(arg.id, kinds)).then_some(arg.id)
        };
        match bad {
            Some(id) => {
                let given = self.type_of(id);
                let name = given.name();
                let message = format!("error during formatting: {message}, was given {name}");
                Err(Problem {
                    id: Some(id),
                    message,
                })
            }
            None => Ok(size + 1),
        }
    }

    fn formatted(&self, text: &str, args: &[Expr]) -> Result<(), Problem> {
        let mut rest = text.as_bytes();
        let mut used = 0;
        while let Some((first, after)) = rest.split_first() {
            rest = after;
            if *first != b'%' {
                continue;
            }
            if let Some(after) = rest.strip_prefix(b"%") {
                rest = after;
                continue;
            }
            if rest.is_empty() {
                return Err(problem("unexpected end of string"));
            }
            let Some(arg) = args.get(used) else {
                return Err(problem(format!("index {used} out of range")));
            };
            let size = self.argument(rest, arg)?;
            rest = rest.get(size..).unwrap_or_default();
            used += 1;
        }
        if args.len() > used {
            let given = args.len();
            return Err(problem(format!(
                "too many arguments supplied to string.format (expected {used}, got {given})"
            )));
        }
        Ok(())
    }

    fn call(&mut self, id: Id, function: &str, target: Option<&Expr>, args: &[Expr]) {
        if function == "format"
            && let Some(Node::Constant(Constant::String(text))) = target.map(|target| &target.node)
            && let [
                Expr {
                    node: Node::List(items),
                    ..
                },
            ] = args
            && let Err(problem) = self.formatted(text, items)
        {
            let at = self.places.get(problem.id.unwrap_or(id));
            self.issues.add(at, problem.message);
        }
        let Some(Expr {
            id,
            node: Node::Constant(constant),
        }) = args.first()
        else {
            return;
        };
        let valid = match (function, constant) {
            ("duration", Constant::String(text)) => duration(text).is_some(),
            ("timestamp", Constant::String(text)) => timestamp(text).is_some(),
            ("timestamp", Constant::Int(seconds)) => (MIN_SECONDS..=MAX_SECONDS).contains(seconds),
            ("matches", Constant::String(text)) => pattern::check(text).is_ok(),
            ("duration" | "timestamp", Constant::Null) => false,
            _ => true,
        };
        if !valid {
            self.issues
                .add(self.places.get(*id), format!("invalid {function} argument"));
        }
    }

    pub(super) fn visit(&mut self, expr: &Expr) {
        match &expr.node {
            Node::Unknown | Node::Constant(_) | Node::Ident(_) => {}
            Node::Select { operand, .. } => self.visit(operand),
            Node::Call {
                function,
                target,
                args,
            } => {
                self.call(expr.id, function, target.as_deref(), args);
                for part in target.as_deref().into_iter().chain(args) {
                    self.visit(part);
                }
            }
            Node::List(items) => items.iter().for_each(|item| self.visit(item)),
            Node::Map(entries) => entries.iter().for_each(|entry| {
                self.visit(&entry.key);
                self.visit(&entry.value);
            }),
            Node::Struct { fields, .. } => fields.iter().for_each(|field| self.visit(&field.value)),
            Node::Fold(fold) => {
                for part in [
                    &fold.range,
                    &fold.initial,
                    &fold.condition,
                    &fold.step,
                    &fold.result,
                ] {
                    self.visit(part);
                }
            }
        }
    }
}
