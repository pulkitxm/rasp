use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use super::expression::{Traversal, free, start};
use super::functions::{self, Failure};
use super::module::repeat;
use super::types::{self, Problems};
use super::value::{Type, Value, convert, type_of, unify};
use crate::hcl::ast::{Attribute, Call, Expr, ExprKind, For, Operator, Part, Step, Template};
use crate::hcl::label::decode;
use crate::text::Span;

const MAX_NODES: usize = 10_000;
const MAX_TEXT: usize = 65_536;
const MAX_STEPS: usize = 1_000;
const MAX_CHAIN: usize = 64;

pub(super) const UNKNOWN: Value = Value::Unknown(Type::Any);

#[derive(Debug, Default)]
pub(super) struct Scope<'m, 'a> {
    pub(super) base: PathBuf,
    pub(super) module: String,
    pub(super) variables: HashMap<String, Value>,
    pub(super) wrong: HashMap<String, (usize, Span)>,
    pub(super) locals: HashMap<&'a str, (usize, &'m Expr<'a>)>,
    pub(super) calls: Vec<(usize, &'m Attribute<'a>)>,
}

#[derive(Debug)]
pub(super) struct Problem {
    pub(super) file: usize,
    pub(super) span: Span,
    pub(super) message: String,
}

type Steps<'e, 'a> = [(&'e Step<'a>, Span)];

pub(super) struct Evaluator<'m, 'a> {
    scope: Option<&'m Scope<'m, 'a>>,
    file: usize,
    cache: HashMap<&'a str, Option<Value>>,
    active: Vec<&'a str>,
    called: bool,
    pub(super) inputs: HashSet<String>,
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

fn size(value: &Value) -> usize {
    match value {
        Value::Text(text) if text.len() > MAX_TEXT => MAX_NODES,
        Value::List(items) => 1 + items.iter().map(size).sum::<usize>(),
        Value::Object(items) => 1 + items.values().map(size).sum::<usize>(),
        _ => 1,
    }
}

fn bounded(value: Value) -> Value {
    if size(&value) >= MAX_NODES {
        UNKNOWN
    } else {
        value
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
    (0_u32..)
        .zip(items)
        .find(|(at, _)| (f64::from(*at) - wanted).abs() < f64::EPSILON)
        .map(|(_, item)| item)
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
                .zip(items)
                .collect(),
        ),
        Value::Object(items) => Some(
            items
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
            active: Vec::new(),
            called: false,
            inputs: HashSet::new(),
            bound: Vec::new(),
            each: None,
            count: None,
            problems: Vec::new(),
        }
    }

    pub(super) fn resolve(&mut self, file: usize, expr: &Expr<'a>) -> bool {
        self.file = file;
        let mut found = Vec::new();
        free(expr, &mut Vec::new(), &mut found);
        found
            .iter()
            .filter(|reference| !self.check(reference))
            .count()
            == 0
    }

    pub(super) fn eval_in(&mut self, file: usize, expr: &Expr<'a>) -> Option<Value> {
        let before = self.problems.len();
        _ = self.resolve(file, expr);
        let value = self.eval(expr);
        (self.problems.len() == before).then_some(value)
    }

    pub(super) fn quiet(&mut self, file: usize, expr: &Expr<'a>) -> Option<Value> {
        let before = self.problems.len();
        let value = self.eval_in(file, expr);
        self.problems.truncate(before);
        value
    }

    fn fail(&mut self, span: Span, message: impl Into<String>) -> Value {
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

    pub(super) fn calls(&mut self, scope: &'m Scope<'m, 'a>) -> bool {
        if std::mem::replace(&mut self.called, true) {
            return true;
        }
        let outer = self.file;
        let active = std::mem::take(&mut self.active);
        let before = self.problems.len();
        for (file, attribute) in &scope.calls {
            if matches!(attribute.name.text, "count" | "for_each") {
                _ = repeat(*file, attribute, self);
            } else if self.inputs.contains(attribute.name.text) {
                _ = self.resolve(*file, &attribute.value);
            }
        }
        self.file = outer;
        self.active = active;
        self.problems.len() == before
    }

    fn local(&mut self, scope: &'m Scope<'m, 'a>, name: &'a str) -> Option<Value> {
        if let Some(value) = self.cache.get(name) {
            return value.clone();
        }
        let (file, expr) = scope.locals.get(name)?;
        if self.active.contains(&name) {
            return None;
        }
        if self.active.len() >= MAX_CHAIN {
            return Some(UNKNOWN);
        }
        let outer = self.file;
        let bound = std::mem::take(&mut self.bound);
        self.active.push(name);
        let value = self.eval_in(*file, expr).map(bounded);
        _ = self.active.pop();
        self.bound = bound;
        self.file = outer;
        _ = self.cache.insert(name, value.clone());
        value
    }

    pub(super) fn eval(&mut self, expr: &Expr<'a>) -> Value {
        match &expr.kind {
            ExprKind::Number(text) => text.parse().map_or(UNKNOWN, Value::Number),
            ExprKind::Bool(value) => Value::Bool(*value),
            ExprKind::Null => Value::Null,
            ExprKind::Paren(inner) => self.eval(inner),
            ExprKind::Template(template) => self.template(template),
            ExprKind::Variable(name) => self.variable(name, expr.span),
            ExprKind::Access(..) => self.access(expr),
            ExprKind::Call(call) => self.call(expr.span, call),
            ExprKind::Tuple(items) => bounded(Value::List(
                items.iter().map(|item| self.eval(item)).collect(),
            )),
            ExprKind::Object(items) => self.object(items),
            ExprKind::For(for_expr) => self.for_expression(for_expr),
            ExprKind::Conditional(parts) => self.conditional(parts),
            ExprKind::Binary(operator, parts) => self.binary(expr.span, *operator, parts),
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

    fn object(&mut self, items: &[(Expr<'a>, Expr<'a>)]) -> Value {
        let mut known = true;
        let mut output = BTreeMap::new();
        for (key, value) in items {
            let name = self.key(key);
            let content = self.eval(value);
            if let Some(name) = name.text() {
                _ = output.insert(name, content);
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
            bounded(Value::Object(output))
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
                        self.each_item(names, items, |evaluator| evaluator.parts(body, raw))
                            .into_iter()
                            .collect()
                    })
                }
            };
            output = output
                .zip(text)
                .map(|(output, text)| output + &text)
                .filter(|text| text.len() <= MAX_TEXT);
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
        let items = elements(value);
        if items.is_none() {
            self.reject(expr.span, "`for` needs a list, a set, a map or an object");
        }
        items.filter(|items| items.len() <= MAX_STEPS)
    }

    fn each_item<T>(
        &mut self,
        (key_name, value_name): (Option<&'a str>, &'a str),
        items: Vec<(Value, Value)>,
        mut run: impl FnMut(&mut Self) -> T,
    ) -> Vec<T> {
        let outer = self.bound.len();
        items
            .into_iter()
            .map(|(key, value)| {
                self.bound.extend(key_name.map(|name| (name, key)));
                self.bound.push((value_name, value));
                let output = run(self);
                self.bound.truncate(outer);
                output
            })
            .collect()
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

    fn access(&mut self, expr: &Expr<'a>) -> Value {
        let mut steps = Vec::new();
        let mut head = expr;
        let mut named = None;
        while let ExprKind::Access(base, step) = &head.kind {
            if let (ExprKind::Variable(root), Step::Attribute(name)) = (&base.kind, step)
                && self.scope.is_some()
                && !self.bound.iter().any(|(bound, _)| bound == root)
            {
                named = Some((*root, name.text));
                break;
            }
            steps.push((step, Span::new(base.span.end, head.span.end)));
            head = base;
        }
        steps.reverse();
        let value = match named {
            Some((root, name)) => self.reference(root, name),
            None => self.eval(head),
        };
        self.apply(value, &steps)
    }

    fn apply(&mut self, mut value: Value, steps: &Steps<'_, 'a>) -> Value {
        let mut rest = steps;
        while let Some(((step, span), next)) = rest.split_first() {
            rest = next;
            let found = match step {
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
                Step::FullSplat => return self.splat(value, rest),
                Step::AttributeSplat => {
                    let inner = rest
                        .iter()
                        .take_while(|(step, _)| {
                            matches!(step, Step::Attribute(_) | Step::LegacyIndex(_))
                        })
                        .count();
                    let (inner, outer) = rest.split_at_checked(inner).unwrap_or((rest, &[]));
                    let value = self.splat(value, inner);
                    return self.apply(value, outer);
                }
            };
            value = found
                .unwrap_or_else(|| self.fail(*span, "this value has no such attribute or index"));
        }
        value
    }

    fn splat(&mut self, value: Value, steps: &Steps<'_, 'a>) -> Value {
        match value {
            Value::Null => Value::List(Vec::new()),
            Value::List(items) => {
                let items = items.into_iter().map(|item| self.apply(item, steps));
                bounded(Value::List(items.collect()))
            }
            Value::Unknown(Type::List(inner) | Type::Set(inner)) => {
                _ = self.apply(Value::Unknown(*inner), steps);
                Value::Unknown(Type::List(Box::new(Type::Any)))
            }
            Value::Unknown(Type::Any) => UNKNOWN,
            value @ Value::Unknown(_) => {
                _ = self.apply(value, steps);
                UNKNOWN
            }
            value => Value::List(vec![self.apply(value, steps)]),
        }
    }

    fn reference(&mut self, root: &'a str, name: &'a str) -> Value {
        let Some(scope) = self.scope else {
            return UNKNOWN;
        };
        match (root, name) {
            ("var", _) => scope.variables.get(name).cloned().unwrap_or(UNKNOWN),
            ("local", _) => self.local(scope, name).unwrap_or(UNKNOWN),
            ("path", "module") => Value::Text(scope.module.clone()),
            ("path", "root") => Value::Text(".".to_owned()),
            ("path", _) => Value::Text(scope.base.display().to_string()),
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
        let mut values = Vec::new();
        let last = call.arguments.len().saturating_sub(1);
        for (at, argument) in call.arguments.iter().enumerate() {
            let value = self.eval(argument);
            if !call.expanded || at < last {
                values.push((start(argument), value));
                continue;
            }
            match value {
                Value::List(items) => {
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
        let results = self.each_item(names, items, |evaluator| {
            let keep = match &for_expr.condition {
                Some(condition) => evaluator.filter(condition),
                None => Some(true),
            };
            if keep == Some(false) {
                return Some(None);
            }
            let name = for_expr.key.as_ref().map(|key| evaluator.eval(key));
            let value = evaluator.eval(&for_expr.value);
            keep.map(|_| Some((name, value)))
        });
        let mut known = !for_expr.grouped;
        let mut list = Vec::new();
        let mut object = BTreeMap::new();
        for result in results {
            let Some(result) = result else {
                known = false;
                continue;
            };
            let Some((name, value)) = result else {
                continue;
            };
            let (Some(name), Some(key)) = (name, &for_expr.key) else {
                list.push(value);
                continue;
            };
            let text = name.text();
            if text.is_none() && !matches!(name, Value::Unknown(_)) {
                self.reject(key.span, "this value cannot be a key");
            }
            known &= text.is_some();
            if let Some(text) = text
                && object.insert(text, value).is_some()
                && !for_expr.grouped
            {
                self.reject(
                    key.span,
                    "two items have the same key: group them with `...`",
                );
            }
        }
        if !known {
            UNKNOWN
        } else if for_expr.object {
            bounded(Value::Object(object))
        } else {
            bounded(Value::List(list))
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
        expr: &Expr<'a>,
        value: &Value,
        read: impl Fn(&Value) -> Option<T>,
        wanted: &Type,
    ) -> Option<T> {
        if convert(value, wanted).is_err() {
            self.reject(expr.span, "this operator cannot use this value");
        }
        read(value)
    }

    fn logic(&mut self, span: Span, and: bool, [left, right]: &[Expr<'a>; 2]) -> Value {
        let (left_value, left_problems) = self.apart(left);
        let (right_value, right_problems) = self.apart(right);
        let before = self.problems.len();
        let first = self.operand(left, &left_value, Value::bool, &Type::Bool);
        let second = self.operand(right, &right_value, Value::bool, &Type::Bool);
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

    fn binary(&mut self, span: Span, operator: Operator, parts: &[Expr<'a>; 2]) -> Value {
        if matches!(operator, Operator::And | Operator::Or) {
            return self.logic(span, operator == Operator::And, parts);
        }
        let [left, right] = parts;
        let before = self.problems.len();
        let (first, second) = (self.eval(left), self.eval(right));
        let kind = match operator {
            Operator::Add
            | Operator::Subtract
            | Operator::Multiply
            | Operator::Divide
            | Operator::Modulo => Type::Number,
            _ => Type::Bool,
        };
        if matches!(operator, Operator::Equal | Operator::NotEqual) {
            if self.problems.len() > before || !first.is_known() || !second.is_known() {
                return Value::Unknown(kind);
            }
            return Value::Bool((first == second) == (operator == Operator::Equal));
        }
        let numbers = self
            .operand(left, &first, Value::number, &Type::Number)
            .zip(self.operand(right, &second, Value::number, &Type::Number));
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
            self.operand(inner, &value, Value::bool, &Type::Bool)
                .map_or(Value::Unknown(Type::Bool), |value| Value::Bool(!value))
        } else {
            self.operand(inner, &value, Value::number, &Type::Number)
                .map_or(Value::Unknown(Type::Number), |value| Value::Number(-value))
        }
    }
}

fn literal(text: &str) -> String {
    text.replace("$${", "${").replace("%%{", "%{")
}
