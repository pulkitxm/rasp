/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::ast::{ACCUMULATOR, Expr, FieldEntry, Fold, Id, Node};
use super::checker::Facts;
use super::functions::{self, NO_OVERLOAD};
use super::scope::{Meaning, Provider};
use super::types::{Kind, Type};
use super::value::{Answer, Object, Trouble, Value, fault};
use crate::buf::pattern;
use crate::limit;

const BUDGET: usize = 5_000_000;
const MAX_PATTERNS: usize = 16;
const PATTERN_COST: usize = 300_000;
const ITEM_COST: usize = 4;

type Pattern = Result<Option<regex::bytes::Regex>, String>;

#[derive(Debug)]
pub(in super::super) struct Meter {
    left: Cell<usize>,
    patterns: RefCell<HashMap<Rc<str>, Rc<Pattern>>>,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            left: Cell::new(BUDGET),
            patterns: RefCell::default(),
        }
    }
}

impl Meter {
    fn charge(&self, cost: usize) -> Answer<()> {
        let left = self.left.get().saturating_sub(cost);
        self.left.set(left);
        if left == 0 || limit::step() {
            Err(Trouble::Unsure)
        } else {
            Ok(())
        }
    }

    fn pattern(&self, text: &Rc<str>) -> Rc<Pattern> {
        let mut patterns = self.patterns.borrow_mut();
        if patterns.len() >= MAX_PATTERNS {
            patterns.clear();
        }
        let make = || Rc::new(pattern::check(text).map(|()| pattern::compile(text)));
        Rc::clone(patterns.entry(Rc::clone(text)).or_insert_with(make))
    }

    pub(super) fn matches(&self, text: &str, pattern: &Rc<str>) -> Answer {
        self.charge(1 + text.len() + pattern.len())?;
        if !self.patterns.borrow().contains_key(pattern) {
            self.charge(PATTERN_COST)?;
            if limit::look() {
                return Err(Trouble::Unsure);
            }
        }
        match &*self.pattern(pattern) {
            Ok(Some(regex)) if text.is_ascii() || !pattern.contains(r"\B") => {
                Ok(Value::Bool(regex.is_match(text.as_bytes())))
            }
            Ok(_) => Err(Trouble::Unsure),
            Err(message) => fault(message.as_str()),
        }
    }
}

pub(super) struct Evaluator<'e> {
    pub(super) provider: &'e dyn Provider,
    pub(super) facts: &'e Facts,
    pub(super) variables: &'e [(&'e str, Option<Value>)],
    pub(super) meter: &'e Meter,
    pub(super) locals: Vec<(Rc<str>, Answer)>,
}

fn is_plain(value: &Value) -> bool {
    matches!(value, Value::Text(_) | Value::Bool(_))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "only numbers without a fraction are converted"
)]
fn whole(item: &Value) -> Answer<i64> {
    match item {
        Value::Int(at) => Ok(*at),
        Value::Uint(at) => i64::try_from(*at).map_err(|_| Trouble::Unsure),
        Value::Double(at) if at.fract() == 0.0 && at.abs() < 1e15 => Ok(*at as i64),
        _ => Err(Trouble::Unsure),
    }
}

fn index(container: &Value, item: &Value) -> Answer {
    match (container, item) {
        (Value::List(items), _) if item.is_number() => {
            let at = whole(item)?;
            let found = usize::try_from(at).ok().and_then(|at| items.get(at));
            found.map_or_else(
                || fault(format!("index out of bounds: {}", item.plain())),
                |item| Ok(item.clone()),
            )
        }
        (Value::Map(_), _) if item.is_number() || is_plain(item) => match container.entry(item) {
            Some(value) => Ok(value.clone()),
            None => fault(format!("no such key: {}", item.plain())),
        },
        (Value::List(_), _) if is_plain(item) => {
            let name = item.type_name();
            fault(format!("unsupported index type '{name}' in list"))
        }
        (Value::List(_) | Value::Map(_) | Value::Message(_), _) => Err(Trouble::Unsure),
        _ if item.is_number() || is_plain(item) => fault(format!("no such key: {}", item.plain())),
        _ => Err(Trouble::Unsure),
    }
}

fn product(args: &[Value], most: usize) -> usize {
    let mut sizes = args.iter().map(|value| value.size(most));
    let first = sizes.next().unwrap_or_default();
    let rest = sizes.fold(0, usize::saturating_add);
    first
        .saturating_mul(rest)
        .saturating_add(first)
        .saturating_add(rest)
}

fn is_keyed(value: &Value) -> bool {
    match value {
        Value::Map(_) | Value::Message(_) => true,
        Value::List(items) => items
            .iter()
            .any(|item| matches!(item, Value::Map(_) | Value::Message(_) | Value::List(_))),
        _ => false,
    }
}

fn cost(name: &str, args: &[Value], most: usize) -> usize {
    let whole = || args.iter().map(|value| value.size(most));
    let whole = || whole().fold(0, usize::saturating_add);
    let own = || args.iter().map(Value::own_size).sum();
    match (name, args) {
        ("_+_", [Value::List(left), Value::List(right)]) => {
            ITEM_COST * (1 + left.len() + right.len())
        }
        ("_[_]" | "getField", [Value::Map(entries), key]) => {
            entries.len().saturating_mul(key.own_size())
        }
        ("replace" | "join" | "contains" | "indexOf" | "lastIndexOf", _) => product(args, most),
        ("unique", [list]) => {
            let size = list.size(most);
            size.saturating_mul(size)
        }
        ("@in" | "_==_" | "_!=_", _) if args.iter().any(is_keyed) => product(args, most),
        ("format" | "split", _) => whole().saturating_mul(4 * ITEM_COST),
        ("@in" | "_==_" | "_!=_", _) => whole(),
        _ => own(),
    }
}

impl Evaluator<'_> {
    fn logical(&mut self, terms: &[Expr], decisive: bool) -> Answer {
        let mut trouble = None;
        for term in terms {
            let found = match self.run(term) {
                Ok(Value::Bool(value)) if value == decisive => return Ok(Value::Bool(value)),
                Ok(Value::Bool(_)) => continue,
                Ok(_) => Trouble::Fault(NO_OVERLOAD.to_owned()),
                Err(found) => found,
            };
            trouble = Some(match (trouble, found) {
                (_, Trouble::Unsure) | (Some(Trouble::Unsure), _) => Trouble::Unsure,
                (Some(first), _) => first,
                (None, found) => found,
            });
        }
        trouble.map_or(Ok(Value::Bool(!decisive)), Err)
    }

    fn field_type(&self, message: &str, name: &str) -> Answer<Type> {
        match self.provider.field(message, name) {
            Some(ty) => Ok(ty),
            None => fault(format!("no such field '{name}'")),
        }
    }

    fn select(&self, value: &Value, name: &str) -> Answer {
        match value {
            Value::Message(object) => {
                if let Some(value) = object.field(name) {
                    return Ok(value.clone());
                }
                let ty = self.field_type(&object.name, name)?;
                Value::initial(self.provider, &object.name, name, &ty)
            }
            _ => index(value, &Value::text(name)),
        }
    }

    fn has(&self, value: &Value, name: &str) -> Answer {
        match value {
            Value::Message(object) => {
                self.field_type(&object.name, name)?;
                Ok(Value::Bool(object.field(name).is_some()))
            }
            Value::Map(_) => Ok(Value::Bool(value.entry(&Value::text(name)).is_some())),
            _ => Err(Trouble::Unsure),
        }
    }

    fn known(&self, id: Id, name: &str) -> Answer {
        match self.facts.meanings.get(&id) {
            Some(Meaning::Local) => {
                let mut locals = self.locals.iter().rev();
                let found = locals.find(|(found, _)| **found == *name);
                let found = found.map_or(Err(Trouble::Unsure), |(_, value)| value.clone());
                if let Err(Trouble::Fault(message)) = &found {
                    self.meter.charge(message.len())?;
                }
                found
            }
            Some(Meaning::Variable(name)) => {
                let mut variables = self.variables.iter();
                let found = variables.find(|(found, _)| **found == **name);
                found
                    .and_then(|(_, value)| value.clone())
                    .ok_or(Trouble::Unsure)
            }
            Some(Meaning::Constant(value)) => Ok(Value::Int(*value)),
            Some(Meaning::Type(ty)) => Ok(Value::Type(ty.name().into())),
            Some(Meaning::Function) | None => Err(Trouble::Unsure),
        }
    }

    fn fold(&mut self, fold: &Fold) -> Answer {
        let items: Vec<Value> = match self.run(&fold.range)? {
            Value::List(items) => {
                self.meter.charge(ITEM_COST.saturating_mul(items.len()))?;
                items.to_vec()
            }
            Value::Map(entries) => {
                self.meter.charge(ITEM_COST.saturating_mul(entries.len()))?;
                entries.iter().map(|(key, _)| key.clone()).collect()
            }
            value => {
                let name = value.go_name().ok_or(Trouble::Unsure)?;
                return fault(format!("got '{name}', expected iterable type"));
            }
        };
        let size = self.locals.len();
        let initial = self.run(&fold.initial);
        self.locals.push((ACCUMULATOR.into(), initial));
        for item in items {
            self.meter.charge(1)?;
            self.locals.push((Rc::clone(&fold.variable), Ok(item)));
            let next = match self.run(&fold.condition) {
                Ok(Value::Bool(true)) => Some(self.run(&fold.step)),
                Ok(Value::Bool(false)) => None,
                Ok(_) => Some(Err(Trouble::Unsure)),
                Err(trouble) => Some(Err(trouble)),
            };
            self.locals.truncate(size + 1);
            let Some(next) = next else { break };
            let stopped = matches!(next, Err(Trouble::Unsure));
            if let Some(accumulator) = self.locals.last_mut() {
                accumulator.1 = next;
            }
            if stopped {
                break;
            }
        }
        let result = self.run(&fold.result);
        self.locals.truncate(size);
        result
    }

    fn call(&mut self, id: Id, name: &str, target: Option<&Expr>, args: &[Expr]) -> Answer {
        match (name, args) {
            ("_&&_", _) => return self.logical(args, false),
            ("_||_", _) => return self.logical(args, true),
            ("_?_:_", [condition, yes, no]) => {
                return match self.run(condition)? {
                    Value::Bool(true) => self.run(yes),
                    Value::Bool(false) => self.run(no),
                    _ => fault(NO_OVERLOAD),
                };
            }
            ("@not_strictly_false", [value]) => {
                return match self.run(value) {
                    Ok(Value::Bool(value)) => Ok(Value::Bool(value)),
                    Err(Trouble::Unsure) => Err(Trouble::Unsure),
                    _ => Ok(Value::Bool(true)),
                };
            }
            ("@in", [_, container]) if matches!(&container.node, Node::List(items) if items.is_empty()) =>
            {
                return Ok(Value::Bool(false));
            }
            _ => {}
        }
        let spaced = self.facts.meanings.get(&id) == Some(&Meaning::Function);
        let mut values = Vec::with_capacity(args.len() + 1);
        for arg in target.filter(|_| !spaced).into_iter().chain(args) {
            values.push(self.run(arg)?);
        }
        let most = self.meter.left.get();
        self.meter.charge(cost(name, &values, most))?;
        match (name, values.as_slice()) {
            ("quote", _) if spaced => functions::call("strings.quote", &values),
            _ if spaced => Err(Trouble::Unsure),
            ("_[_]" | "getField", [Value::Message(_), Value::Text(name)]) => values
                .first()
                .map_or(Err(Trouble::Unsure), |value| self.select(value, name)),
            ("_[_]", [container, item]) => index(container, item),
            ("getField", [container @ (Value::List(_) | Value::Map(_)), item]) => {
                index(container, item)
            }
            ("getField", _) => Err(Trouble::Unsure),
            ("matches", [Value::Text(text), Value::Text(pattern)]) => {
                self.meter.matches(text, pattern)
            }
            _ => functions::call(name, &values),
        }
    }

    fn message(&mut self, id: Id, name: &str, entries: &[FieldEntry]) -> Answer {
        let Some(Meaning::Type(ty)) = self.facts.meanings.get(&id) else {
            return Err(Trouble::Unsure);
        };
        let ty = ty.clone();
        let mut fields = Vec::with_capacity(entries.len());
        for entry in entries {
            fields.push((Rc::clone(&entry.name), self.run(&entry.value)?));
        }
        let number = |name: &str| {
            let found = fields.iter().find(|(found, _)| **found == *name);
            match found {
                Some((_, Value::Int(value))) => Some(*value),
                Some(_) => None,
                None => Some(0),
            }
        };
        let (seconds, nanos) = number("seconds")
            .zip(number("nanos"))
            .ok_or(Trouble::Unsure)?;
        let is_small = (0..1_000_000_000).contains(&nanos);
        match ty.kind() {
            Kind::Timestamp if is_small => Ok(Value::Timestamp(seconds, nanos)),
            Kind::Duration if is_small => seconds
                .checked_mul(1_000_000_000)
                .and_then(|seconds| seconds.checked_add(nanos))
                .map(Value::Duration)
                .ok_or(Trouble::Unsure),
            Kind::Struct if !ty.is_nullable() && fields.is_empty() => {
                Ok(Value::Message(Rc::new(Object {
                    name: name.strip_prefix('.').unwrap_or(name).into(),
                    fields,
                })))
            }
            _ => Err(Trouble::Unsure),
        }
    }

    pub(super) fn run(&mut self, expr: &Expr) -> Answer {
        self.meter.charge(1)?;
        match &expr.node {
            Node::Unknown => Err(Trouble::Unsure),
            Node::Constant(constant) => Ok(constant.into()),
            Node::Ident(name) => self.known(expr.id, name),
            Node::Select { .. } if self.facts.meanings.contains_key(&expr.id) => {
                self.known(expr.id, "")
            }
            Node::Select {
                operand,
                field,
                test,
            } => {
                let value = self.run(operand)?;
                if *test {
                    self.has(&value, field)
                } else {
                    self.select(&value, field)
                }
            }
            Node::Call {
                function,
                target,
                args,
            } => self.call(expr.id, function, target.as_deref(), args),
            Node::List(items) => {
                let items: Answer<Vec<_>> = items.iter().map(|item| self.run(item)).collect();
                Ok(Value::List(Rc::new(items?)))
            }
            Node::Map(entries) => {
                let mut values: Vec<(Value, Value)> = Vec::with_capacity(entries.len());
                for entry in entries {
                    let (key, value) = (self.run(&entry.key)?, self.run(&entry.value)?);
                    let size = key.own_size().saturating_mul(1 + values.len());
                    self.meter.charge(size)?;
                    match values.iter_mut().find(|(found, _)| found.equals(&key)) {
                        Some(found) => found.1 = value,
                        None => values.push((key, value)),
                    }
                }
                Ok(Value::Map(Rc::new(values)))
            }
            Node::Struct { name, fields } => self.message(expr.id, name, fields),
            Node::Fold(fold) => self.fold(fold),
        }
    }
}
