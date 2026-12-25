use crate::actions::budget::Budget;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use super::ExprError;
use super::availability::{Availability, special_function_keys};
use super::json::{self, JsonFault};
use super::parser::{CompareOp, Expr, LogicalOp};
use super::types::{ObjectTy, Ty};
use super::untrusted::Checker;
use crate::actions::go::{atoi, quote, quotes, sorted_quotes, sub};

type Variables = BTreeMap<&'static str, Ty>;

const AVAILABILITY_URL: &str =
    "https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability";
const VARIABLE_NAMES_URL: &str = "https://docs.github.com/en/actions/learn-github-actions/variables#naming-conventions-for-configuration-variables";

struct Signature {
    name: &'static str,
    returns: Ty,
    params: Vec<Ty>,
    variadic: bool,
    constant: bool,
}

impl std::fmt::Display for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let params: Vec<String> = self.params.iter().map(ToString::to_string).collect();
        let dots = if self.variadic { "..." } else { "" };
        write!(
            f,
            "{}({}{dots}) -> {}",
            self.name,
            params.join(", "),
            self.returns
        )
    }
}

const fn signature(
    name: &'static str,
    params: Vec<Ty>,
    variadic: bool,
    returns: Ty,
    constant: bool,
) -> Signature {
    Signature {
        name,
        returns,
        params,
        variadic,
        constant,
    }
}

static FUNCTIONS: LazyLock<BTreeMap<&'static str, Vec<Signature>>> = LazyLock::new(|| {
    use Ty::{Any, Bool, String};
    let strings = || Ty::array(String, false);
    let status = |name| vec![signature(name, Vec::new(), false, Bool, false)];
    let pair = |name| vec![signature(name, vec![String, String], false, Bool, true)];
    BTreeMap::from([
        (
            "contains",
            vec![
                signature("contains", vec![String, String], false, Bool, true),
                signature(
                    "contains",
                    vec![Ty::array(Any, false), Any],
                    false,
                    Bool,
                    true,
                ),
            ],
        ),
        ("startswith", pair("startsWith")),
        ("endswith", pair("endsWith")),
        (
            "format",
            vec![signature("format", vec![String, Any], true, String, true)],
        ),
        (
            "join",
            vec![
                signature("join", vec![strings(), String], false, String, true),
                signature("join", vec![strings()], false, String, true),
            ],
        ),
        (
            "tojson",
            vec![signature("toJSON", vec![Any], false, String, true)],
        ),
        (
            "fromjson",
            vec![signature("fromJSON", vec![String], false, Any, false)],
        ),
        (
            "hashfiles",
            vec![signature("hashFiles", vec![String], true, String, false)],
        ),
        ("success", status("success")),
        ("always", status("always")),
        ("cancelled", status("cancelled")),
        ("failure", status("failure")),
        (
            "case",
            vec![signature("case", vec![Bool, Any, Any], true, Any, true)],
        ),
    ])
});

const GITHUB_STRINGS: [&str; 40] = [
    "action",
    "action_path",
    "action_ref",
    "action_repository",
    "action_status",
    "actor",
    "actor_id",
    "api_url",
    "base_ref",
    "env",
    "event_name",
    "event_path",
    "graphql_url",
    "head_ref",
    "job",
    "output",
    "path",
    "ref",
    "ref_name",
    "ref_type",
    "repository",
    "repository_id",
    "repository_owner",
    "repository_owner_id",
    "repository_visibility",
    "repositoryurl",
    "run_attempt",
    "run_id",
    "run_number",
    "secret_source",
    "server_url",
    "sha",
    "state",
    "step_summary",
    "token",
    "triggering_actor",
    "workflow",
    "workflow_ref",
    "workflow_sha",
    "workspace",
];

fn github(event: ObjectTy) -> Ty {
    let strings = GITHUB_STRINGS.iter().map(|name| (*name, Ty::String));
    Ty::object(ObjectTy::strict(strings.chain([
        ("artifact_cache_size_limit", Ty::Number),
        ("event", Ty::object(event)),
        ("ref_protected", Ty::Bool),
        ("retention_days", Ty::Number),
    ])))
}

static VARIABLES: LazyLock<Variables> = LazyLock::new(|| {
    let strict = |props: &[(&str, Ty)]| Ty::object(ObjectTy::strict(props.iter().cloned()));
    let string_map = || Ty::object(ObjectTy::map(Ty::String));
    let empty = || Ty::object(ObjectTy::default());
    let service = strict(&[
        ("id", Ty::String),
        ("network", Ty::String),
        ("ports", string_map()),
    ]);
    let runner = [
        "name",
        "os",
        "arch",
        "temp",
        "tool_cache",
        "debug",
        "environment",
    ]
    .map(|name| (name, Ty::String));
    BTreeMap::from([
        ("github", github(ObjectTy::loose())),
        ("env", string_map()),
        (
            "job",
            strict(&[
                ("check_run_id", Ty::Number),
                (
                    "container",
                    strict(&[("id", Ty::String), ("network", Ty::String)]),
                ),
                ("services", Ty::object(ObjectTy::map(service))),
                ("status", Ty::String),
            ]),
        ),
        ("steps", empty()),
        ("runner", strict(&runner)),
        ("secrets", string_map()),
        (
            "strategy",
            Ty::object(ObjectTy {
                mapped: Some(Ty::Any),
                ..ObjectTy::strict([
                    ("fail-fast", Ty::Bool),
                    ("job-index", Ty::Number),
                    ("job-total", Ty::Number),
                    ("max-parallel", Ty::Number),
                ])
            }),
        ),
        ("matrix", empty()),
        ("needs", empty()),
        ("inputs", empty()),
        ("vars", string_map()),
    ])
});

#[derive(Debug)]
pub(crate) struct Sema<'a> {
    budget: &'a Budget,
    variables: Variables,
    untrusted: Option<Checker>,
    availability: Availability,
    config_variables: Option<&'a [String]>,
    errors: Vec<ExprError>,
}

fn error_at(expr: &Expr<'_>, message: String) -> ExprError {
    let token = expr.token();
    ExprError {
        message,
        line: token.line,
        column: token.column,
    }
}

fn ordinal(number: usize) -> String {
    let suffix = match (number % 10, number % 100) {
        (1, rest) if rest != 11 => "st",
        (2, rest) if rest != 12 => "nd",
        (3, rest) if rest != 13 => "rd",
        _ => "th",
    };
    format!("{number}{suffix}")
}

fn format_placeholders(text: &str) -> BTreeSet<i64> {
    let mut found = BTreeSet::new();
    let mut add = |start: usize, end: usize| {
        _ = found.insert(atoi(sub(text, start, end)).unwrap_or(i64::MAX));
    };
    let mut start: Option<usize> = None;
    let mut end: Option<usize> = None;
    for (index, c) in text.char_indices() {
        let Some(from) = start else {
            if c == '{' {
                start = Some(index + 1);
            }
            continue;
        };
        let Some(to) = end else {
            match c {
                '{' | '}' if index == from => start = None,
                '}' => end = Some(index),
                '0'..='9' => {}
                '{' => start = Some(index + 1),
                _ => start = None,
            }
            continue;
        };
        if c == '}' {
            continue;
        }
        if (index - to) % 2 == 1 {
            add(from, to);
        }
        start = (c == '{').then_some(index + 1);
        end = None;
    }
    if let (Some(from), Some(to)) = (start, end)
        && (text.len() - to) % 2 == 1
    {
        add(from, to);
    }
    found
}

fn check_signature(
    call: &Expr<'_>,
    args: &[Expr<'_>],
    signature: &Signature,
    types: &[Ty],
) -> Option<ExprError> {
    let (wanted, given) = (signature.params.len(), types.len());
    if (signature.variadic && wanted > given) || (!signature.variadic && wanted != given) {
        let at_least = if signature.variadic { "at least " } else { "" };
        return Some(error_at(
            call,
            format!(
                "number of arguments is wrong. function {} takes {at_least}{wanted} parameters but {given} arguments are given",
                quote(&signature.to_string())
            ),
        ));
    }
    let params = signature
        .params
        .iter()
        .chain(signature.params.last().into_iter().cycle());
    for (index, ((arg, ty), param)) in args.iter().zip(types).zip(params).enumerate() {
        if !param.assignable(ty) {
            return Some(error_at(
                arg,
                format!(
                    "{} argument of function call is not assignable. {} cannot be assigned to {}. called function type is {}",
                    ordinal(index + 1),
                    quote(&ty.to_string()),
                    quote(&param.to_string()),
                    quote(&signature.to_string())
                ),
            ));
        }
    }
    None
}

fn comparable(op: CompareOp, left: &Ty, right: &Ty) -> bool {
    if !op.is_equality() {
        return matches!(left, Ty::Any | Ty::Number | Ty::String)
            && matches!(right, Ty::Any | Ty::Number | Ty::String);
    }
    match (left, right) {
        (Ty::Any | Ty::Null, _) => true,
        (Ty::Number | Ty::Bool | Ty::String, _) => !matches!(right, Ty::Object(_) | Ty::Array(_)),
        (Ty::Object(_), _) => matches!(right, Ty::Object(_) | Ty::Null | Ty::Any),
        (Ty::Array(left), Ty::Array(right)) => comparable(op, &left.elem, &right.elem),
        (Ty::Array(_), _) => matches!(right, Ty::Null | Ty::Any),
    }
}

impl<'a> Sema<'a> {
    pub(crate) fn new(
        check_untrusted: bool,
        availability: Availability,
        config_variables: Option<&'a [String]>,
        budget: &'a Budget,
    ) -> Self {
        Self {
            budget,
            variables: VARIABLES.clone(),
            untrusted: check_untrusted.then(Checker::default),
            availability,
            config_variables,
            errors: Vec::new(),
        }
    }

    pub(crate) fn set(&mut self, name: &'static str, ty: &Arc<ObjectTy>) {
        _ = self.variables.insert(name, Ty::Object(Arc::clone(ty)));
    }

    pub(crate) fn set_secrets(&mut self, ty: &ObjectTy) {
        let mut secrets = ObjectTy::strict([
            ("github_token", Ty::String),
            ("actions_step_debug", Ty::String),
            ("actions_runner_debug", Ty::String),
        ]);
        secrets
            .props
            .extend(ty.props.iter().map(|(name, ty)| (name.clone(), ty.clone())));
        _ = self.variables.insert("secrets", Ty::object(secrets));
    }

    pub(crate) fn add_inputs(&mut self, ty: &Arc<ObjectTy>) {
        let merged = match self.variables.get("inputs") {
            Some(Ty::Object(own)) if !own.props.is_empty() || !own.is_strict() => {
                ObjectTy::merge(own, ty)
            }
            _ => Arc::clone(ty),
        };
        self.set("inputs", &merged);
    }

    pub(crate) fn add_dispatch_inputs(&mut self, ty: &Arc<ObjectTy>) {
        self.add_inputs(ty);
        let inputs = ObjectTy::strict(ty.props.keys().map(|name| (name.as_str(), Ty::String)));
        let mut event = ObjectTy::loose();
        _ = event.props.insert("inputs".to_owned(), Ty::object(inputs));
        _ = self.variables.insert("github", github(event));
    }

    pub(crate) fn check(mut self, expr: &Expr<'_>) -> (Ty, Vec<ExprError>) {
        let ty = self.expr(expr);
        if let Some(mut checker) = self.untrusted.take() {
            checker.end();
            self.errors.append(&mut checker.errors);
        }
        (ty, self.errors)
    }

    fn error(&mut self, expr: &Expr<'_>, message: String) -> Ty {
        if self.budget.spend(message.len()) {
            self.errors.push(error_at(expr, message));
        }
        Ty::Any
    }

    fn expr(&mut self, expr: &Expr<'_>) -> Ty {
        if let Some(checker) = &mut self.untrusted {
            checker.enter(expr);
        }
        let ty = match expr {
            Expr::Variable { name, token } => self.variable(expr, name, token.value),
            Expr::Null(_) => Ty::Null,
            Expr::Bool(_) => Ty::Bool,
            Expr::Number(_) => Ty::Number,
            Expr::String { .. } => Ty::String,
            Expr::Property { receiver, property } => self.property(expr, receiver, property),
            Expr::Filter { receiver } => self.filter(expr, receiver),
            Expr::Index { operand, index } => self.index(expr, operand, index),
            Expr::Call { callee, args, .. } => self.call(expr, callee, args),
            Expr::Not { operand, .. } => {
                let ty = self.expr(operand);
                if !Ty::Bool.assignable(&ty) {
                    _ = self.error(
                        expr,
                        format!(
                            "type of operand of ! operator {} is not assignable to type \"bool\"",
                            quote(&ty.to_string())
                        ),
                    );
                }
                Ty::Bool
            }
            Expr::Compare { op, left, right } => {
                let (left, right) = (self.expr(left), self.expr(right));
                if !comparable(*op, &left, &right) {
                    _ = self.error(
                        expr,
                        format!(
                            "{} value cannot be compared to {} value with {} operator",
                            quote(&left.to_string()),
                            quote(&right.to_string()),
                            quote(op.symbol())
                        ),
                    );
                }
                Ty::Bool
            }
            Expr::Logical { op, first, rest } => self.logical(*op, first, rest),
        };
        if let Some(checker) = &mut self.untrusted {
            checker.leave(expr);
        }
        ty
    }

    fn logical(&mut self, op: LogicalOp, first: &Expr<'_>, rest: &[Expr<'_>]) -> Ty {
        let Some((last, middle)) = rest.split_last() else {
            return self.expr(first);
        };
        let truthy = op == LogicalOp::Or;
        let mut types = vec![self.narrowed(first, truthy)];
        for term in middle {
            types.push(self.narrowed(term, truthy));
        }
        let last = self.expr(last);
        types
            .iter()
            .rev()
            .fold(last, |right, left| left.merge(&right))
    }

    fn narrowed(&mut self, expr: &Expr<'_>, truthy: bool) -> Ty {
        match expr {
            Expr::Logical { op, first, rest } => match rest.split_first() {
                Some((second, rest)) if truthy == (*op == LogicalOp::And) => {
                    _ = self.expr(first);
                    self.logical(*op, second, rest)
                }
                _ => self.logical(*op, first, rest),
            },
            Expr::Not { operand, .. } => self.narrowed(operand, !truthy),
            _ => self.expr(expr),
        }
    }

    fn variable(&mut self, expr: &Expr<'_>, name: &str, written: &str) -> Ty {
        let Some(ty) = self.variables.get(name).cloned() else {
            let available = quotes(self.variables.keys());
            return self.error(
                expr,
                format!(
                    "undefined variable {}. available variables are {available}",
                    quote(written)
                ),
            );
        };
        let contexts = self.availability.contexts;
        if !contexts.contains(&name) {
            let notes = match contexts {
                [] => "no context is available here".to_owned(),
                [only] => format!("available context is {}", quote(only)),
                _ => format!("available contexts are {}", quotes(contexts)),
            };
            _ = self.error(
                expr,
                format!(
                    "context {} is not allowed here. {notes}. see {AVAILABILITY_URL} for more details",
                    quote(name)
                ),
            );
        }
        ty
    }

    fn property(&mut self, expr: &Expr<'_>, receiver: &Expr<'_>, property: &str) -> Ty {
        match self.expr(receiver) {
            Ty::Any => Ty::Any,
            Ty::Object(object) => {
                if let Some(ty) = object.props.get(property) {
                    return ty.clone();
                }
                if let Some(mapped) = &object.mapped {
                    if matches!(receiver, Expr::Variable { name, .. } if name == "vars") {
                        self.config_variable(expr, property);
                    }
                    return mapped.clone();
                }
                self.error(
                    expr,
                    format!(
                        "property {} is not defined in object type {object}",
                        quote(property)
                    ),
                )
            }
            Ty::Array(array) if array.is_deref() => match &array.elem {
                Ty::Any => Ty::Array(array),
                Ty::Object(object) => {
                    let elem = object
                        .props
                        .get(property)
                        .or(object.mapped.as_ref())
                        .cloned()
                        .unwrap_or_else(|| {
                            self.error(
                                expr,
                                format!(
                                    "property {} is not defined in object type {object} as element of filtered array",
                                    quote(property)
                                ),
                            )
                        });
                    Ty::array(elem, true)
                }
                elem => self.error(
                    expr,
                    format!(
                        "property filtered by {} at object filtering must be type of object but got {}",
                        quote(property),
                        quote(&elem.to_string())
                    ),
                ),
            },
            ty => self.error(
                expr,
                format!(
                    "receiver of object dereference {} must be type of object but got {}",
                    quote(property),
                    quote(&ty.to_string())
                ),
            ),
        }
    }

    fn config_variable(&mut self, expr: &Expr<'_>, name: &str) {
        let quoted = quote(name);
        let message = if name.starts_with("github_") {
            format!(
                "configuration variable name {quoted} must not start with the GITHUB_ prefix (case insensitive). note: see the convention at {VARIABLE_NAMES_URL}"
            )
        } else if !name
            .chars()
            .all(|c| matches!(c, '0'..='9' | 'a'..='z' | '_'))
        {
            format!(
                "configuration variable name {quoted} can only contain alphabets, decimal numbers, and '_'. note: see the convention at {VARIABLE_NAMES_URL}"
            )
        } else {
            match self.config_variables {
                None => return,
                Some([]) => format!(
                    "no configuration variable is allowed since the variables list is empty in actionlint.yaml. you may forget adding the variable {quoted} to the list"
                ),
                Some(known) if known.iter().any(|v| v.eq_ignore_ascii_case(name)) => return,
                Some(known) => format!(
                    "undefined configuration variable {quoted}. defined configuration variables in actionlint.yaml are {}",
                    sorted_quotes(known)
                ),
            }
        };
        _ = self.error(expr, message);
    }

    fn filter(&mut self, expr: &Expr<'_>, receiver: &Expr<'_>) -> Ty {
        match self.expr(receiver) {
            Ty::Any => Ty::array(Ty::Any, true),
            Ty::Array(array) => {
                array.set_deref();
                Ty::Array(array)
            }
            Ty::Object(object) => match &object.mapped {
                Some(Ty::Any) => Ty::array(Ty::Any, true),
                Some(Ty::Object(mapped)) => Ty::array(Ty::Object(Arc::clone(mapped)), true),
                Some(mapped) => self.error(
                    expr,
                    format!(
                        "elements of object at receiver of object filtering `.*` must be type of object but got {}. the type of receiver was {}",
                        quote(&mapped.to_string()),
                        quote(&object.to_string())
                    ),
                ),
                None if object.props.values().any(|ty| matches!(ty, Ty::Object(_))) => {
                    Ty::array(Ty::Any, true)
                }
                None => self.error(
                    expr,
                    format!(
                        "object type {} cannot be filtered by object filtering `.*` since it has no object element",
                        quote(&object.to_string())
                    ),
                ),
            },
            ty => self.error(
                expr,
                format!(
                    "receiver of object filtering `.*` must be type of array or object but got {}",
                    quote(&ty.to_string())
                ),
            ),
        }
    }

    fn index(&mut self, expr: &Expr<'_>, operand: &Expr<'_>, index: &Expr<'_>) -> Ty {
        let index_ty = self.expr(index);
        match self.expr(operand) {
            Ty::Any => Ty::Any,
            Ty::Array(array) => {
                if matches!(index_ty, Ty::Any | Ty::Number) {
                    return array.elem.clone();
                }
                self.error(
                    index,
                    format!(
                        "index access of array must be type of number but got {}",
                        quote(&index_ty.to_string())
                    ),
                )
            }
            Ty::Object(object) => match (&index_ty, index) {
                (Ty::Any, _) => Ty::Any,
                (Ty::String, Expr::String { value, .. }) => object
                    .props
                    .get(value)
                    .or(object.mapped.as_ref())
                    .cloned()
                    .unwrap_or_else(|| {
                        self.error(
                            expr,
                            format!(
                                "property {} is not defined in object type {object}",
                                quote(value)
                            ),
                        )
                    }),
                (Ty::String, _) => object.mapped.clone().unwrap_or(Ty::Any),
                _ => self.error(
                    index,
                    format!(
                        "property access of object must be type of string but got {}",
                        quote(&index_ty.to_string())
                    ),
                ),
            },
            ty => self.error(
                expr,
                format!(
                    "index access operand must be type of object or array but got {}",
                    quote(&ty.to_string())
                ),
            ),
        }
    }

    fn call(&mut self, expr: &Expr<'_>, callee: &str, args: &[Expr<'_>]) -> Ty {
        let name = callee.to_ascii_lowercase();
        let functions = &*FUNCTIONS;
        let Some(signatures) = functions.get(name.as_str()) else {
            return self.error(
                expr,
                format!(
                    "undefined function {}. available functions are {}",
                    quote(callee),
                    quotes(functions.keys())
                ),
            );
        };
        let types: Vec<Ty> = args.iter().map(|arg| self.expr(arg)).collect();
        let mut errors = Vec::new();
        for signature in signatures {
            match check_signature(expr, args, signature, &types) {
                None => return self.builtin(expr, &name, callee, args, signature),
                Some(error) => errors.push(error),
            }
        }
        self.errors.append(&mut errors);
        Ty::Any
    }

    fn builtin(
        &mut self,
        expr: &Expr<'_>,
        name: &str,
        callee: &str,
        args: &[Expr<'_>],
        signature: &Signature,
    ) -> Ty {
        if let Some(keys) = special_function_keys(name)
            && !self.availability.functions.contains(&name)
        {
            let callee = quote(callee);
            _ = self.error(
                expr,
                format!(
                    "calling function {callee} is not allowed here. {callee} is only available in {}. see {AVAILABILITY_URL} for more details",
                    quotes(keys)
                ),
            );
        }
        match (name, args.first()) {
            ("format", Some(Expr::String { value, .. })) => {
                self.format_call(expr, value, args.len() - 1);
            }
            ("fromjson", Some(literal @ Expr::String { value, .. })) => {
                match json::type_of(value) {
                    Ok(ty) => return ty,
                    Err(JsonFault::Syntax { message, offset }) => {
                        _ = self.error(
                            literal,
                            format!(
                                "broken JSON string is passed to fromJSON() at offset {offset}: {message}"
                            ),
                        );
                    }
                    Err(JsonFault::TooDeep) => {
                        self.budget.note_depth();
                        _ = self.error(
                            literal,
                            "JSON string passed to fromJSON() is nested too deeply to be checked"
                                .to_owned(),
                        );
                    }
                    Err(JsonFault::Unusable) => {}
                }
            }
            ("case", _) if args.len().is_multiple_of(2) => {
                _ = self.error(
                    expr,
                    format!(
                        "case() requires an odd number of arguments (pred/value pairs + default) but got {}",
                        args.len()
                    ),
                );
            }
            _ => {}
        }
        signature.returns.clone()
    }

    fn format_call(&mut self, expr: &Expr<'_>, text: &str, given: usize) {
        let mut placeholders = format_placeholders(text);
        let shown = quote(text);
        for index in 0..i64::try_from(given).unwrap_or(i64::MAX) {
            if self.budget.is_spent() {
                return;
            }
            if !placeholders.remove(&index) {
                _ = self.error(
                    expr,
                    format!(
                        "format string {shown} does not contain placeholder {{{index}}}. remove argument which is unused in the format string"
                    ),
                );
            }
        }
        for index in placeholders {
            if self.budget.is_spent() {
                return;
            }
            _ = self.error(
                expr,
                format!(
                    "format string {shown} contains placeholder {{{index}}} but only {given} arguments are given to format"
                ),
            );
        }
    }
}

pub(crate) fn is_constant(expr: &Expr<'_>) -> bool {
    match expr {
        Expr::Null(_) | Expr::Bool(_) | Expr::Number(_) | Expr::String { .. } => true,
        Expr::Variable { .. }
        | Expr::Property { .. }
        | Expr::Filter { .. }
        | Expr::Index { .. } => false,
        Expr::Not { operand, .. } => is_constant(operand),
        Expr::Compare { left, right, .. } => is_constant(left) && is_constant(right),
        Expr::Logical { first, rest, .. } => is_constant(first) && rest.iter().all(is_constant),
        Expr::Call { callee, args, .. } => {
            args.iter().all(is_constant)
                && FUNCTIONS
                    .get(callee.to_ascii_lowercase().as_str())
                    .is_some_and(|signatures| signatures.iter().all(|s| s.constant))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::expr::availability::Key;
    use crate::actions::expr::lexer::Lexer;
    use crate::actions::expr::parser::parse;

    fn check(source: &str) -> (String, Vec<String>) {
        let source = format!("{source}}}}}");
        let expr = parse(&mut Lexer::new(&source)).unwrap();
        let (ty, errors) =
            Sema::new(true, Key::Step.availability(), None, &Budget::new(0)).check(&expr);
        (
            ty.to_string(),
            errors.into_iter().map(|e| e.message).collect(),
        )
    }

    #[test]
    fn placeholders() {
        let found = |text| format_placeholders(text).into_iter().collect::<Vec<_>>();
        assert_eq!(found("{0} {{1}} {{{2}}} {3}}}"), [0, 2, 3]);
        assert_eq!(found("{0}} {} {a} {1"), Vec::<i64>::new());
    }

    #[test]
    fn narrowing() {
        assert_eq!(check("github.ref && 60 || 20").0, "number");
        assert_eq!(check("fromJSON('[1, 2]')").0, "array<number>");
    }

    #[test]
    fn untrusted_inputs() {
        let errors = check("github.event.commits.*.message").1;
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("\"github.event.commits.*.message\""))
        );
        assert_eq!(check("contains(github.event.issue.title, 'x')").1.len(), 0);
        assert_eq!(check("github['event']['issue'].title").1.len(), 1);
    }
}
