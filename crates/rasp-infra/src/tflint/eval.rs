use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use super::expression::{Traversal, free, start};
use super::functions::{self, Failure};
use super::module::repeat;
use super::types::{self, Problems};
use super::value::{MAX_WEIGHT, Type, Value, convert, type_of, unify};
use crate::hcl::ast::{
    Access, Attribute, Binary, Call, Expr, ExprKind, For, Link, Operator, Part, Step, Template,
};
use crate::hcl::label::decode;
use crate::limit;
use crate::text::Span;

const MAX_TEXT: usize = 65_536;
const MAX_STEPS: usize = 1_000;
const MAX_CHAIN: usize = 64;
const MAX_DEPTH: usize = 256;
const MAX_FUEL: usize = 1_000_000;
const MAX_PROBLEMS: usize = 10_000;
const MAX_HELD: usize = 64 * MAX_WEIGHT;

pub(super) const UNKNOWN: Value = Value::Unknown(Type::Any);

#[derive(Debug, Default)]
pub(super) struct Scope<'m, 'a> {
    pub(super) open: bool,
    pub(super) base: PathBuf,
    pub(super) module: String,
    pub(super) variables: HashMap<String, Value>,
    pub(super) wrong: HashMap<String, (usize, Span)>,
    pub(super) locals: HashMap<&'a str, (usize, &'m Expr<'a>)>,
    calls: HashMap<&'a str, Vec<(usize, &'m Attribute<'a>)>>,
    known: RefCell<HashMap<&'a str, Value>>,
    failed: RefCell<HashMap<&'a str, Problem>>,
    todo: RefCell<HashMap<&'a str, Vec<usize>>>,
    held: Cell<usize>,
}

impl<'m, 'a> Scope<'m, 'a> {
    pub(super) fn add_call(&mut self, file: usize, attribute: &'m Attribute<'a>) {
        let same = self.calls.entry(attribute.name.text).or_default();
        let todo = self.todo.get_mut().entry(attribute.name.text).or_default();
        todo.push(same.len());
        same.push((file, attribute));
    }

    fn fail(&self, name: &'a str, problem: Option<&Problem>) {
        let mut failed = self.failed.borrow_mut();
        let first = problem.cloned().or_else(|| {
            let needs = self.needs(name);
            needs
                .iter()
                .rev()
                .find_map(|need| failed.get(need).cloned())
        });
        if let Some(first) = first {
            _ = failed.insert(name, first);
        }
    }

    fn needs(&self, name: &str) -> Vec<&'a str> {
        let mut found = Vec::new();
        if let Some((_, expr)) = self.locals.get(name) {
            free(expr, &mut found);
        }
        let locals = found.iter().rev().filter(|found| found.root == "local");
        locals.filter_map(|found| found.name(0)).collect()
    }

    pub(super) fn new(base: PathBuf, module: String) -> Self {
        Self {
            base,
            module,
            ..Self::default()
        }
    }

    fn hold(&self, value: Value) -> Value {
        let held = self.held.get() + value.weight().unwrap_or(MAX_WEIGHT);
        if held > MAX_HELD {
            return UNKNOWN;
        }
        self.held.set(held);
        value
    }
}

#[derive(Debug, Clone)]
pub(super) struct Problem {
    pub(super) file: usize,
    pub(super) span: Span,
    pub(super) message: String,
}

struct Operand {
    before: usize,
    span: Span,
    value: Value,
}

pub(super) struct Evaluator<'m, 'a> {
    scope: Option<&'m Scope<'m, 'a>>,
    file: usize,
    cache: HashMap<&'a str, Option<Value>>,
    active: HashSet<&'a str>,
    circles: usize,
    called: bool,
    reports: bool,
    depth: usize,
    fuel: usize,
    cut: bool,
    pub(super) inputs: BTreeSet<String>,
    bound: Vec<(&'a str, Value)>,
    pub(super) each: Option<(Value, Value)>,
    pub(super) count: Option<Value>,
    pub(super) problems: Vec<Problem>,
}

pub(super) fn constant(expr: &Expr<'_>) -> Result<Value, Problems> {
    let mut evaluator = Evaluator::new(None);
    let value = evaluator.eval(expr);
    if evaluator.problems.is_empty() {
        Ok(value)
    } else {
        Err(evaluator
            .problems
            .into_iter()
            .map(|problem| (problem.span, problem.message))
            .collect())
    }
}

fn bounded(value: Value) -> Value {
    if value.weight().is_some() {
        value
    } else {
        UNKNOWN
    }
}

#[derive(Debug, Default)]
struct Load(usize);

impl Load {
    fn add(&mut self, value: &Value) -> bool {
        self.0 += value.weight().unwrap_or(MAX_WEIGHT);
        self.0 < MAX_WEIGHT
    }
}

fn member(value: &Value, name: &str) -> Option<Value> {
    match value {
        Value::Object(items) => items.get(name).cloned(),
        Value::Unknown(Type::Any) => Some(UNKNOWN),
        Value::Unknown(Type::Map(inner)) => Some(Value::Unknown((**inner).clone())),
        Value::Unknown(Type::Object(fields)) => {
            Some(Value::Unknown(fields.get(name)?.kind.clone()))
        }
        _ => None,
    }
}

fn at<'v, T>(items: &'v [T], index: &Value) -> Option<&'v T> {
    let wanted = index.number()?;
    let at = wanted.round();
    let near = (at - wanted).abs() < f64::EPSILON;
    let at = format!("{:.0}", at.abs()).parse::<usize>().ok()?;
    items.get(at).filter(|_| near && (at == 0 || wanted > 0.0))
}

fn index(value: &Value, index: &Value) -> Option<Value> {
    if matches!(index, Value::Null | Value::List(_) | Value::Object(_)) {
        return None;
    }
    if let Value::Unknown(_) = index {
        return match value {
            Value::Unknown(Type::List(inner) | Type::Map(inner)) => {
                Some(Value::Unknown((**inner).clone()))
            }
            Value::List(_)
            | Value::Object(_)
            | Value::Unknown(Type::Any | Type::Object(_) | Type::Tuple(_)) => Some(UNKNOWN),
            _ => None,
        };
    }
    match value {
        Value::List(items) => at(items, index).cloned(),
        Value::Unknown(Type::List(inner)) => {
            index.number().map(|_| Value::Unknown((**inner).clone()))
        }
        Value::Unknown(Type::Tuple(kinds)) => at(kinds, index).cloned().map(Value::Unknown),
        _ => member(value, &index.text()?),
    }
}

fn elements(value: Value) -> Option<Vec<(Value, Value)>> {
    match value {
        Value::List(items) => Some(
            (0_u32..)
                .map(|index| Value::Number(f64::from(index)))
                .zip(Rc::unwrap_or_clone(items))
                .collect(),
        ),
        Value::Object(items) => Some(
            Rc::unwrap_or_clone(items)
                .into_iter()
                .map(|(key, value)| (Value::Text(key), value))
                .collect(),
        ),
        _ => None,
    }
}

const fn is_open(value: &Value) -> bool {
    matches!(value, Value::Unknown(kind) if !matches!(kind, Type::Bool | Type::Number | Type::Text))
}

impl<'m, 'a> Evaluator<'m, 'a> {
    pub(super) fn new(scope: Option<&'m Scope<'m, 'a>>) -> Self {
        Self {
            scope,
            file: 0,
            cache: HashMap::new(),
            active: HashSet::new(),
            circles: 0,
            called: false,
            reports: false,
            depth: 0,
            fuel: MAX_FUEL,
            cut: false,
            inputs: BTreeSet::new(),
            bound: Vec::new(),
            each: None,
            count: None,
            problems: Vec::new(),
        }
    }

    pub(super) fn resolve(&mut self, file: usize, expr: &Expr<'a>) -> bool {
        self.file = file;
        let mut found = Vec::new();
        free(expr, &mut found);
        found
            .iter()
            .filter(|reference| !self.check(reference))
            .count()
            == 0
    }

    pub(super) fn eval_in(&mut self, file: usize, expr: &Expr<'a>) -> Option<Value> {
        let before = self.problems.len();
        let is_resolved = self.resolve(file, expr);
        let value = self.eval(expr);
        (is_resolved && self.problems.len() == before).then_some(value)
    }

    pub(super) fn quiet(&mut self, file: usize, expr: &Expr<'a>) -> Option<Value> {
        let before = self.problems.len();
        let value = self.eval_in(file, expr);
        self.problems.truncate(before);
        value
    }

    pub(super) fn wrong_steps(&mut self, file: usize, expr: &Expr<'a>) -> Vec<Span> {
        self.file = file;
        self.problems.clear();
        _ = self.eval(expr);
        self.problems
            .drain(..)
            .filter(|problem| problem.file == file)
            .map(|problem| problem.span)
            .collect()
    }

    fn stop(&mut self) -> Value {
        self.cut = true;
        self.fuel = 0;
        UNKNOWN
    }

    fn burn(&mut self, value: &Value) -> bool {
        let cost = value.weight().unwrap_or(MAX_WEIGHT) >> 9;
        self.fuel = self.fuel.saturating_sub(cost);
        self.fuel > 0
    }

    fn fail(&mut self, span: Span, message: impl Into<String>) -> Value {
        if self.problems.len() >= MAX_PROBLEMS {
            _ = self.stop();
        }
        self.problems.push(Problem {
            file: self.file,
            span,
            message: message.into(),
        });
        UNKNOWN
    }

    pub(super) fn reject(&mut self, span: Span, message: &str) {
        _ = self.fail(span, message);
    }

    fn check(&mut self, reference: &Traversal<'a>) -> bool {
        let Some(scope) = self.scope else {
            return true;
        };
        let name = reference.name(0);
        let message = match (reference.root, name) {
            (_, Some("")) => return true,
            ("var", Some(name)) if !scope.variables.contains_key(name) => {
                format!("the variable `{name}` is not declared")
            }
            ("var", Some(name)) => {
                let Some((file, span)) = scope.wrong.get(name) else {
                    return true;
                };
                self.problems.push(Problem {
                    file: *file,
                    span: *span,
                    message: format!("the value given for `{name}` does not have its type"),
                });
                return false;
            }
            ("local", Some(name)) => match scope.locals.get(name) {
                None => format!("the local value `{name}` is not declared"),
                Some(_) if self.active.contains(&name) => {
                    self.circles += 1;
                    format!("`local.{name}` depends on itself")
                }
                Some(_) => return self.local(scope, name).is_some(),
            },
            ("module", Some(_)) => return self.calls(scope),
            ("path", Some(name)) if !matches!(name, "module" | "root" | "cwd") => {
                format!("`path.{name}` does not exist")
            }
            ("terraform", Some(name)) if !matches!(name, "workspace" | "applying") => {
                format!("`terraform.{name}` does not exist")
            }
            ("data", Some(name)) if reference.names.len() < 2 => {
                format!("`data.{name}` needs the name of a data source")
            }
            (_, Some(_)) | ("self" | "each" | "count", None) => return true,
            (root, None) => format!("`{root}` is not a value that can be used here"),
        };
        let names = usize::from(name.is_some());
        let end = reference
            .ends
            .get(names)
            .copied()
            .unwrap_or(reference.span.end);
        _ = self.fail(Span::new(reference.span.start, end), message);
        false
    }

    pub(super) fn report_calls(&mut self, scope: &'m Scope<'m, 'a>) {
        self.reports = true;
        _ = self.calls(scope);
        self.reports = false;
    }

    fn calls(&mut self, scope: &'m Scope<'m, 'a>) -> bool {
        if std::mem::replace(&mut self.called, true) {
            return true;
        }
        let outer = self.file;
        let active = std::mem::take(&mut self.active);
        let before = self.problems.len();
        let inputs = std::mem::take(&mut self.inputs);
        for name in inputs
            .iter()
            .map(String::as_str)
            .chain(["count", "for_each"])
        {
            let Some((name, calls)) = scope.calls.get_key_value(name) else {
                continue;
            };
            let mut todo = scope.todo.take();
            if let Some(todo) = todo.get_mut(name) {
                todo.retain(|index| {
                    let call = calls.get(*index);
                    call.is_some_and(|call| !self.is_done(*call))
                });
            }
            _ = scope.todo.replace(todo);
        }
        self.inputs = inputs;
        self.file = outer;
        self.active = active;
        self.problems.len() == before
    }

    fn is_done(&mut self, (file, attribute): (usize, &'m Attribute<'a>)) -> bool {
        if limit::step() {
            return true;
        }
        let outer = std::mem::take(&mut self.cut);
        let before = self.problems.len();
        if matches!(attribute.name.text, "count" | "for_each") {
            _ = repeat(file, attribute, self);
        } else {
            _ = self.resolve(file, &attribute.value);
        }
        let is_whole = !self.cut;
        self.cut |= outer;
        is_whole && (self.reports || self.problems.len() == before)
    }

    fn local(&mut self, scope: &'m Scope<'m, 'a>, name: &'a str) -> Option<Value> {
        if let Some(value) = self.cache.get(name) {
            return value.clone();
        }
        if let Some(value) = scope.known.borrow().get(name) {
            return Some(value.clone());
        }
        if let Some(problem) = scope.failed.borrow().get(name) {
            self.problems.push(problem.clone());
            _ = self.cache.insert(name, None);
            return None;
        }
        if self.active.contains(&name) {
            return None;
        }
        if self.depth >= MAX_DEPTH {
            self.cut = true;
            return Some(UNKNOWN);
        }
        if self.active.len() >= MAX_CHAIN {
            return self.chained(scope, name);
        }
        self.held(scope, name)
    }

    fn chained(&mut self, scope: &'m Scope<'m, 'a>, name: &'a str) -> Option<Value> {
        let mut open = vec![(name, scope.needs(name))];
        _ = self.active.insert(name);
        loop {
            let (name, needs) = open.last_mut()?;
            if let Some(next) = needs.pop() {
                let is_ready = self.cache.contains_key(next)
                    || scope.known.borrow().contains_key(next)
                    || !scope.locals.contains_key(next);
                if !is_ready && self.active.insert(next) {
                    open.push((next, scope.needs(next)));
                }
                continue;
            }
            let name = *name;
            _ = open.pop();
            let value = self.held(scope, name);
            if open.is_empty() {
                return value;
            }
        }
    }

    fn held(&mut self, scope: &'m Scope<'m, 'a>, name: &'a str) -> Option<Value> {
        let (file, expr) = scope.locals.get(name)?;
        let outer = self.file;
        let bound = std::mem::take(&mut self.bound);
        let cut = std::mem::take(&mut self.cut);
        let before = self.problems.len();
        _ = self.active.insert(name);
        let value = self.eval_in(*file, expr);
        let value = value.map(|value| scope.hold(bounded(value)));
        _ = self.active.remove(name);
        self.bound = bound;
        self.file = outer;
        match &value {
            Some(value) if self.problems.len() == before && !self.cut => {
                _ = scope.known.borrow_mut().insert(name, value.clone());
            }
            _ => {
                if value.is_none() && !self.cut && self.circles == 0 {
                    scope.fail(name, self.problems.get(before));
                }
                _ = self.cache.insert(name, value.clone());
            }
        }
        self.cut |= cut;
        value
    }

    pub(super) fn eval(&mut self, expr: &Expr<'a>) -> Value {
        if self.depth == 0 {
            self.fuel = MAX_FUEL;
        }
        if self.fuel == 0 || self.depth >= MAX_DEPTH || limit::step() {
            return self.stop();
        }
        self.fuel -= 1;
        self.depth += 1;
        let value = self.kind(expr);
        self.depth -= 1;
        value
    }

    fn kind(&mut self, expr: &Expr<'a>) -> Value {
        match &expr.kind {
            ExprKind::Number(text) => text.parse().map_or(UNKNOWN, Value::Number),
            ExprKind::Bool(value) => Value::Bool(*value),
            ExprKind::Null => Value::Null,
            ExprKind::Paren(inner) => self.eval(inner),
            ExprKind::Template(template) => self.template(template),
            ExprKind::Variable(name) => self.variable(name, expr.span),
            ExprKind::Access(access) => self.access(access),
            ExprKind::Call(call) => self.call(expr.span, call),
            ExprKind::Tuple(items) => self.tuple(items),
            ExprKind::Object(items) => self.object(items),
            ExprKind::For(for_expr) => self.for_expression(for_expr),
            ExprKind::Conditional(parts) => self.conditional(parts),
            ExprKind::Binary(chain) => self.chain(chain),
            ExprKind::Unary(operator, inner) => self.unary(expr.span, *operator, inner),
        }
    }

    fn key(&mut self, key: &Expr<'a>) -> Value {
        match &key.kind {
            ExprKind::Variable(name) => Value::Text((*name).to_owned()),
            ExprKind::Bool(value) => Value::Text(value.to_string()),
            ExprKind::Null => Value::Text("null".to_owned()),
            _ => self.eval(key),
        }
    }

    fn tuple(&mut self, items: &[Expr<'a>]) -> Value {
        let mut load = Load::default();
        let mut output = Vec::new();
        for item in items {
            let value = self.eval(item);
            if load.add(&value) {
                output.push(value);
            }
        }
        if output.len() == items.len() {
            bounded(Value::list(output))
        } else {
            UNKNOWN
        }
    }

    fn object(&mut self, items: &[(Expr<'a>, Expr<'a>)]) -> Value {
        let mut load = Load::default();
        let mut known = true;
        let mut output = BTreeMap::new();
        for (key, value) in items {
            let name = self.key(key);
            let content = self.eval(value);
            if let Some(name) = name.text() {
                known &= load.add(&content);
                if known {
                    _ = output.insert(name, content);
                }
                continue;
            }
            known = false;
            match name {
                Value::Unknown(_) => {}
                Value::Null => self.reject(value.span, "the name of this attribute is `null`"),
                _ => self.reject(key.span, "this value cannot be the name of an attribute"),
            }
        }
        if known {
            bounded(Value::object(output))
        } else {
            UNKNOWN
        }
    }

    fn template(&mut self, template: &Template<'a>) -> Value {
        if let [Part::Interpolation(value)] = &template.parts[..] {
            return self.eval(value);
        }
        self.parts(&template.parts, template.heredoc)
            .map_or(Value::Unknown(Type::Text), Value::Text)
    }

    fn parts(&mut self, parts: &[Part<'a>], raw: bool) -> Option<String> {
        let mut output = Some(String::new());
        for part in parts {
            if let Part::Literal(name) = part {
                self.fuel = self.fuel.saturating_sub(name.text.len() >> 9);
            }
            let text = match part {
                Part::Literal(name) if raw => Some(literal(name.text)),
                Part::Literal(name) => Some(decode(name.text)),
                Part::Interpolation(value) => self.interpolation(value),
                Part::If {
                    condition,
                    then,
                    otherwise,
                } => match self.condition(condition) {
                    Some(true) => self.parts(then, raw),
                    Some(false) => self.parts(otherwise, raw),
                    None => None,
                },
                Part::For {
                    key,
                    value,
                    collection,
                    body,
                } => {
                    let names = (key.map(|name| name.text), value.text);
                    self.collection(collection).and_then(|items| {
                        let mut output = Some(String::new());
                        self.each_item(names, items, |evaluator| {
                            let text = evaluator.parts(body, raw);
                            join(&mut output, text);
                        });
                        output
                    })
                }
            };
            join(&mut output, text);
        }
        output
    }

    fn interpolation(&mut self, value: &Expr<'a>) -> Option<String> {
        let found = self.eval(value);
        let text = found.text();
        if text.is_none() && !matches!(found, Value::Unknown(_)) {
            self.reject(value.span, "this value cannot be part of a string");
        }
        text
    }

    fn condition(&mut self, expr: &Expr<'a>) -> Option<bool> {
        let before = self.problems.len();
        let value = self.eval(expr);
        let found = value.bool();
        if found.is_none() && !matches!(value, Value::Unknown(_)) && self.problems.len() == before {
            self.reject(expr.span, "a condition must be `true` or `false`");
        }
        found
    }

    fn filter(&mut self, expr: &Expr<'a>) -> Option<bool> {
        let before = self.problems.len();
        let value = self.eval(expr);
        let wrong = value == Value::Null || convert(&value, &Type::Bool).is_err();
        if wrong && self.problems.len() == before {
            self.reject(expr.span, "a condition must be `true` or `false`");
        }
        value.bool()
    }

    fn collection(&mut self, expr: &Expr<'a>) -> Option<Vec<(Value, Value)>> {
        let value = self.eval(expr);
        if is_open(&value) {
            return None;
        }
        _ = self.burn(&value);
        let items = elements(value);
        if items.is_none() {
            self.reject(expr.span, "`for` needs a list, a set, a map or an object");
        }
        items.filter(|items| items.len() <= MAX_STEPS)
    }

    fn each_item(
        &mut self,
        (key_name, value_name): (Option<&'a str>, &'a str),
        items: Vec<(Value, Value)>,
        mut run: impl FnMut(&mut Self),
    ) {
        let outer = self.bound.len();
        for (key, value) in items {
            self.bound.extend(key_name.map(|name| (name, key)));
            self.bound.push((value_name, value));
            run(self);
            self.bound.truncate(outer);
        }
    }

    fn variable(&mut self, name: &'a str, span: Span) -> Value {
        if let Some((_, value)) = self.bound.iter().rev().find(|(bound, _)| *bound == name) {
            return value.clone();
        }
        if self.scope.is_some() {
            return UNKNOWN;
        }
        self.fail(
            span,
            format!("`{name}` is not a value that can be used here"),
        )
    }

    fn access(&mut self, access: &Access<'a>) -> Value {
        let mut end = access.base.span.end;
        let mut steps = &access.steps[..];
        if let (ExprKind::Variable(root), Some((link, rest))) =
            (&access.base.kind, steps.split_first())
            && let Step::Attribute(name) = &link.step
            && self.scope.is_some()
            && !self.bound.iter().any(|(bound, _)| bound == root)
        {
            end = link.end;
            steps = rest;
            let value = self.reference(root, name.text);
            return self.apply(value, end, steps);
        }
        let value = self.eval(&access.base);
        self.apply(value, end, steps)
    }

    fn apply(&mut self, mut value: Value, mut end: usize, steps: &[Link<'a>]) -> Value {
        let mut rest = steps;
        while let Some((link, next)) = rest.split_first() {
            if limit::step() {
                return self.stop();
            }
            rest = next;
            let span = Span::new(std::mem::replace(&mut end, link.end), link.end);
            let found = match &link.step {
                Step::Attribute(name) => member(&value, name.text),
                Step::LegacyIndex(name) => {
                    let wanted = name.text.parse().map_or(UNKNOWN, Value::Number);
                    index(&value, &wanted)
                }
                Step::Index(wanted) => {
                    let before = self.problems.len();
                    let wanted = self.eval(wanted);
                    if self.problems.len() > before {
                        value = UNKNOWN;
                        continue;
                    }
                    index(&value, &wanted)
                }
                Step::FullSplat => return self.splat(value, end, rest),
                Step::AttributeSplat => {
                    let inner = rest
                        .iter()
                        .take_while(|link| {
                            matches!(link.step, Step::Attribute(_) | Step::LegacyIndex(_))
                        })
                        .count();
                    let (inner, outer) = rest.split_at_checked(inner).unwrap_or((rest, &[]));
                    value = self.splat(value, end, inner);
                    end = inner.last().map_or(end, |link| link.end);
                    rest = outer;
                    continue;
                }
            };
            value = found
                .unwrap_or_else(|| self.fail(span, "this value has no such attribute or index"));
        }
        value
    }

    fn splat(&mut self, value: Value, end: usize, steps: &[Link<'a>]) -> Value {
        if !self.burn(&value) || self.depth >= MAX_DEPTH {
            return self.stop();
        }
        self.depth += 1;
        let value = self.each_step(value, end, steps);
        self.depth -= 1;
        value
    }

    fn each_step(&mut self, value: Value, end: usize, steps: &[Link<'a>]) -> Value {
        match value {
            Value::Null => Value::list(Vec::new()),
            Value::List(items) => {
                let mut load = Load::default();
                let count = items.len();
                let mut output = Vec::new();
                for item in Rc::unwrap_or_clone(items) {
                    let item = self.apply(item, end, steps);
                    if load.add(&item) {
                        output.push(item);
                    }
                }
                if output.len() == count {
                    bounded(Value::list(output))
                } else {
                    UNKNOWN
                }
            }
            Value::Unknown(Type::List(inner) | Type::Set(inner)) => {
                _ = self.apply(Value::Unknown(*inner), end, steps);
                Value::Unknown(Type::List(Box::new(Type::Any)))
            }
            Value::Unknown(Type::Any) => UNKNOWN,
            value @ Value::Unknown(_) => {
                _ = self.apply(value, end, steps);
                UNKNOWN
            }
            value => bounded(Value::list(vec![self.apply(value, end, steps)])),
        }
    }

    fn reference(&mut self, root: &'a str, name: &'a str) -> Value {
        let Some(scope) = self.scope else {
            return UNKNOWN;
        };
        match (root, name) {
            ("var", _) => scope.variables.get(name).cloned().unwrap_or(UNKNOWN),
            ("local", _) => self.local(scope, name).unwrap_or(UNKNOWN),
            ("path", _) | ("terraform", "workspace") if scope.open => Value::Unknown(Type::Text),
            ("path", "module") => Value::Text(scope.module.clone()),
            ("path", "root") => Value::Text(".".to_owned()),
            ("path", _) => {
                let base: PathBuf = scope.base.components().collect();
                Value::Text(super::slashed(&base))
            }
            ("terraform", "workspace") => Value::Text("default".to_owned()),
            ("terraform", _) => Value::Unknown(Type::Bool),
            ("each", "key") => self.each.clone().map_or(UNKNOWN, |(key, _)| key),
            ("each", "value") => self.each.clone().map_or(UNKNOWN, |(_, value)| value),
            ("count", "index") => self.count.clone().unwrap_or(Value::Unknown(Type::Number)),
            _ => UNKNOWN,
        }
    }

    fn call(&mut self, span: Span, call: &Call<'a>) -> Value {
        let name = call.name.text;
        let name = name.strip_prefix("core::").unwrap_or(name);
        let Some(scope) = self.scope else {
            return self.fail(call.name.span, "a function cannot be called here");
        };
        if name.starts_with("provider::") {
            for argument in &call.arguments {
                _ = self.eval(argument);
            }
            return UNKNOWN;
        }
        let Some(signature) = functions::signature(name) else {
            return self.fail(
                call.name.span,
                format!("the function `{name}` does not exist"),
            );
        };
        match name {
            "try" => return self.attempt(call),
            "can" => {
                let before = self.problems.len();
                let value = call.arguments.first().map(|argument| self.eval(argument));
                let failed = self.problems.len() > before;
                self.problems.truncate(before);
                return match value {
                    Some(value) if failed || value.is_known() => Value::Bool(!failed),
                    _ => Value::Unknown(Type::Bool),
                };
            }
            "convert" => return self.converted(call),
            "templatestring" => return Value::Unknown(Type::Text),
            _ => {}
        }
        let end = Span::new(span.end.saturating_sub(1), span.end);
        if !call.expanded {
            let wrong = call
                .arguments
                .iter()
                .enumerate()
                .find(|(at, _)| signature.parameter(*at).is_none());
            if let Some((_, argument)) = wrong {
                return self.fail(start(argument), format!("`{name}` has too many arguments"));
            }
            if call.arguments.len() < signature.required() {
                return self.fail(end, format!("`{name}` needs more arguments"));
            }
        }
        let before = self.problems.len();
        let mut load = Load::default();
        let mut values = Vec::new();
        let last = call.arguments.len().saturating_sub(1);
        for (at, argument) in call.arguments.iter().enumerate() {
            let value = self.eval(argument);
            _ = self.burn(&value);
            let value = if load.add(&value) { value } else { UNKNOWN };
            if !call.expanded || at < last {
                values.push((start(argument), value));
                continue;
            }
            match value {
                Value::List(items) => {
                    let items = Rc::unwrap_or_clone(items);
                    values.extend(items.into_iter().map(|item| (start(argument), item)));
                }
                value if is_open(&value) => return Value::Unknown(signature.output()),
                _ => self.reject(start(argument), "`...` needs a list, a set or a tuple"),
            }
        }
        let mut arguments = Vec::new();
        for (at, (place, value)) in values.iter().enumerate() {
            let Some(parameter) = signature.parameter(at) else {
                return self.fail(*place, format!("`{name}` has too many arguments"));
            };
            match functions::accept(parameter, value) {
                Some(value) => arguments.push(value),
                None => self.reject(*place, &functions::wrong(name, parameter, value)),
            }
        }
        if self.problems.len() > before {
            return UNKNOWN;
        }
        if arguments.len() < signature.required() {
            return self.fail(end, format!("`{name}` needs more arguments"));
        }
        if scope.open && (name.starts_with("file") || name == "templatefile") {
            return Value::Unknown(signature.output());
        }
        match functions::call(scope, name, &arguments) {
            Ok(Some(value)) => bounded(value),
            Ok(None) => Value::Unknown(signature.output()),
            Err(failure) => {
                let place = match failure {
                    Failure::Argument(at) => values.get(at).map(|(place, _)| *place),
                    Failure::Whole => None,
                };
                self.fail(
                    place.unwrap_or(call.name.span),
                    functions::reason(scope, name, &arguments),
                )
            }
        }
    }

    fn converted(&mut self, call: &Call<'a>) -> Value {
        for (at, argument) in call.arguments.iter().enumerate() {
            if at != 1 {
                _ = self.eval(argument);
            } else if types::decode(argument).is_err() {
                self.reject(start(argument), "`convert` needs a type");
            }
        }
        UNKNOWN
    }

    fn attempt(&mut self, call: &Call<'a>) -> Value {
        let before = self.problems.len();
        for argument in &call.arguments {
            let value = self.eval(argument);
            if self.problems.len() == before {
                return if value.is_known() { value } else { UNKNOWN };
            }
            self.problems.truncate(before);
        }
        self.fail(call.name.span, "every argument of `try` fails")
    }

    fn for_expression(&mut self, for_expr: &For<'a>) -> Value {
        let Some(items) = self.collection(&for_expr.collection) else {
            return UNKNOWN;
        };
        let names = (
            for_expr.key_name.map(|name| name.text),
            for_expr.value_name.text,
        );
        let mut known = !for_expr.grouped;
        let mut load = Load::default();
        let mut list = Vec::new();
        let mut object = BTreeMap::new();
        let mut late = Vec::new();
        self.each_item(names, items, |evaluator| {
            let keep = match &for_expr.condition {
                Some(condition) => evaluator.filter(condition),
                None => Some(true),
            };
            if keep == Some(false) {
                return;
            }
            let name = for_expr.key.as_ref().map(|key| evaluator.eval(key));
            let value = evaluator.eval(&for_expr.value);
            if keep.is_none() {
                known = false;
                return;
            }
            let fits = load.add(&value);
            known &= fits;
            let value = if fits { value } else { Value::Null };
            let (Some(name), Some(key)) = (name, &for_expr.key) else {
                list.extend(fits.then_some(value));
                return;
            };
            let text = name.text();
            if text.is_none() && !matches!(name, Value::Unknown(_)) {
                late.push((key.span, "this value cannot be a key"));
            }
            known &= text.is_some();
            if let Some(text) = text
                && object.insert(text, value).is_some()
                && !for_expr.grouped
            {
                late.push((
                    key.span,
                    "two items have the same key: group them with `...`",
                ));
            }
        });
        for (span, message) in late {
            self.reject(span, message);
        }
        if !known {
            UNKNOWN
        } else if for_expr.object {
            bounded(Value::object(object))
        } else {
            bounded(Value::list(list))
        }
    }

    fn apart(&mut self, expr: &Expr<'a>) -> (Value, Vec<Problem>) {
        let before = self.problems.len();
        let value = self.eval(expr);
        (value, self.problems.split_off(before))
    }

    fn conditional(&mut self, [condition, then, otherwise]: &[Expr<'a>; 3]) -> Value {
        let (left, left_problems) = self.apart(then);
        let (right, right_problems) = self.apart(otherwise);
        if !self.burn(&left) || !self.burn(&right) {
            return self.stop();
        }
        let kind = match (&left, &right) {
            (Value::Null, other) | (other, Value::Null) => Some(type_of(other)),
            _ => unify(&type_of(&left), &type_of(&right)),
        };
        let Some(kind) = kind else {
            return self.fail(
                then.span.to(otherwise.span),
                "the two results of a condition must have the same type",
            );
        };
        match self.condition(condition) {
            Some(true) => {
                self.problems.extend(left_problems);
                left
            }
            Some(false) => {
                self.problems.extend(right_problems);
                right
            }
            None => Value::Unknown(kind),
        }
    }

    fn operand<T>(
        &mut self,
        span: Span,
        value: &Value,
        read: impl Fn(&Value) -> Option<T>,
        wanted: &Type,
    ) -> Option<T> {
        if convert(value, wanted).is_err() {
            self.reject(span, "this operator cannot use this value");
        }
        read(value)
    }

    fn chain(&mut self, chain: &Binary<'a>) -> Value {
        let before = self.problems.len();
        let mut span = chain.first.span;
        let mut value = self.eval(&chain.first);
        for (operator, right) in &chain.rest {
            let left = Operand {
                before,
                span,
                value,
            };
            span = span.to(right.span);
            value = match operator {
                Operator::And | Operator::Or => {
                    self.logic(span, *operator == Operator::And, left, right)
                }
                operator => self.binary(span, *operator, left, right),
            };
        }
        value
    }

    fn logic(&mut self, span: Span, and: bool, left: Operand, right: &Expr<'a>) -> Value {
        let left_problems = self.problems.split_off(left.before);
        let left_value = left.value;
        let (right_value, right_problems) = self.apart(right);
        let before = self.problems.len();
        let first = self.operand(left.span, &left_value, Value::bool, &Type::Bool);
        let second = self.operand(right.span, &right_value, Value::bool, &Type::Bool);
        let wrong = self.problems.len() > before;
        if !wrong && (first == Some(!and) || second == Some(!and)) {
            return Value::Bool(!and);
        }
        let open = left_problems.is_empty() && matches!(left_value, Value::Unknown(_));
        self.problems.extend(left_problems);
        if wrong || !open {
            self.problems.extend(right_problems);
        }
        if !and && first == Some(false) && right_value == Value::Null {
            return self.fail(span, "this operator cannot use `null`");
        }
        match first.zip(second) {
            Some(_) => Value::Bool(and),
            None => Value::Unknown(Type::Bool),
        }
    }

    fn binary(&mut self, span: Span, operator: Operator, left: Operand, right: &Expr<'a>) -> Value {
        let before = left.before;
        let first = left.value;
        let second = self.eval(right);
        let kind = match operator {
            Operator::Add
            | Operator::Subtract
            | Operator::Multiply
            | Operator::Divide
            | Operator::Modulo => Type::Number,
            _ => Type::Bool,
        };
        if matches!(operator, Operator::Equal | Operator::NotEqual) {
            _ = self.burn(&first);
            if self.problems.len() > before || !first.is_known() || !second.is_known() {
                return Value::Unknown(kind);
            }
            return Value::Bool((first == second) == (operator == Operator::Equal));
        }
        let numbers = self
            .operand(left.span, &first, Value::number, &Type::Number)
            .zip(self.operand(right.span, &second, Value::number, &Type::Number));
        if self.problems.len() == before && (first == Value::Null || second == Value::Null) {
            return self.fail(span, "this operator cannot use `null`");
        }
        let Some((first, second)) = numbers else {
            return Value::Unknown(kind);
        };
        match operator {
            Operator::Add => Value::Number(first + second),
            Operator::Subtract => Value::Number(first - second),
            Operator::Multiply => Value::Number(first * second),
            Operator::Divide => Value::Number(first / second),
            Operator::Modulo => Value::Number(first % second),
            Operator::Less => Value::Bool(first < second),
            Operator::LessEqual => Value::Bool(first <= second),
            Operator::Greater => Value::Bool(first > second),
            Operator::GreaterEqual => Value::Bool(first >= second),
            _ => Value::Unknown(kind),
        }
    }

    fn unary(&mut self, span: Span, operator: Operator, inner: &Expr<'a>) -> Value {
        let value = self.eval(inner);
        if value == Value::Null {
            return self.fail(span, "this operator cannot use `null`");
        }
        if operator == Operator::Not {
            self.operand(inner.span, &value, Value::bool, &Type::Bool)
                .map_or(Value::Unknown(Type::Bool), |value| Value::Bool(!value))
        } else {
            self.operand(inner.span, &value, Value::number, &Type::Number)
                .map_or(Value::Unknown(Type::Number), |value| Value::Number(-value))
        }
    }
}

fn join(output: &mut Option<String>, text: Option<String>) {
    let Some(text) = text else {
        *output = None;
        return;
    };
    if let Some(known) = output {
        known.push_str(&text);
        if known.len() > MAX_TEXT {
            *output = None;
        }
    }
}

fn literal(text: &str) -> String {
    text.replace("$${", "${").replace("%%{", "%{")
}
