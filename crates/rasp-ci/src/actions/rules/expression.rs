use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::{Context, Rule};
use crate::actions::ast::{
    CallEvent, CallOutput, Concurrency, Container, DefaultsRun, DispatchEvent, Env, Event, Exec,
    Filter, Flag, InputType, Job, Map, Matrix, MatrixCombination, MatrixRow, Number, Pos, Raw,
    RawKind, Services, Step, Text, WebhookEvent, WorkflowCall, is_expression_assigned,
};
use crate::actions::budget::Budget;
use crate::actions::expr::ExprError;
use crate::actions::expr::availability::Key;
use crate::actions::expr::lexer::Lexer;
use crate::actions::expr::parser::{Expr, TOO_DEEP, parse};
use crate::actions::expr::sema::Sema;
use crate::actions::expr::types::{ObjectTy, Ty};
use crate::actions::go::{from, parse_float, quote};
use crate::actions::metadata::{Interface, Popular, popular_action};
use crate::actions::project::Config;
use crate::actions::report::Reports;

#[derive(Default)]
pub(super) struct Expressions {
    matrix: Option<Arc<ObjectTy>>,
    steps: Option<Arc<ObjectTy>>,
    needs: Option<Arc<ObjectTy>>,
    secrets: Option<Arc<ObjectTy>>,
    inputs: Option<Arc<ObjectTy>>,
    dispatch_inputs: Option<Arc<ObjectTy>>,
    jobs: Option<Arc<ObjectTy>>,
    fixed: HashMap<*const Raw, Ty>,
    dynamic: HashMap<*const Raw, Ty>,
}

struct Typed {
    ty: Ty,
    pos: Pos,
}

struct Checker<'c> {
    types: &'c mut Expressions,
    config: Option<&'c Config>,
    budget: &'c Budget,
    out: &'c mut Reports,
}

fn strings<'k>(names: impl IntoIterator<Item = &'k String>) -> ObjectTy {
    ObjectTy::strict(names.into_iter().map(|name| (name.as_str(), Ty::String)))
}

const fn any_strings() -> ObjectTy {
    ObjectTy::map(Ty::String)
}

fn output_types(interface: &Interface) -> ObjectTy {
    if interface.skip_outputs {
        return ObjectTy::loose();
    }
    let names: Vec<String> = interface.outputs.iter().map(|n| n.to_lowercase()).collect();
    strings(&names)
}

fn set(slot: &mut Option<Arc<ObjectTy>>, name: &str, ty: Ty) {
    let object = slot.get_or_insert_with(Arc::default);
    _ = Arc::make_mut(object).props.insert(name.to_owned(), ty);
}

fn literal_type(text: &str) -> Ty {
    match text.trim() {
        "true" | "false" => Ty::Bool,
        "null" => Ty::Null,
        text if parse_float(text).is_ok() => Ty::Number,
        _ => Ty::String,
    }
}

impl Checker<'_> {
    fn error(&mut self, error: ExprError, base: Pos) {
        if error.message == TOO_DEEP {
            self.budget.note_depth();
        }
        let pos = Pos {
            line: error.line + base.line - 1,
            col: error.column + base.col - 1,
        };
        self.out.add(pos, error.message);
    }

    fn semantics(&mut self, expr: &Expr<'_>, base: Pos, untrusted: bool, key: Key) -> Option<Ty> {
        let variables = self.config.and_then(|config| config.variables.as_deref());
        let mut sema = Sema::new(untrusted, key.availability(), variables, self.budget);
        let types = &self.types;
        for (name, ty) in [
            ("matrix", &types.matrix),
            ("steps", &types.steps),
            ("needs", &types.needs),
            ("jobs", &types.jobs),
        ] {
            if let Some(ty) = ty {
                sema.set(name, ty);
            }
        }
        if let Some(secrets) = &types.secrets {
            sema.set_secrets(secrets);
        }
        let defined = [&types.secrets, &types.inputs, &types.dispatch_inputs];
        let copied = defined.into_iter().flatten().map(|ty| ty.props.len()).sum();
        _ = self.budget.spend(copied);
        if let Some(inputs) = &types.inputs {
            sema.add_inputs(inputs);
        }
        if let Some(inputs) = &types.dispatch_inputs {
            sema.add_dispatch_inputs(inputs);
        }
        let (ty, errors) = sema.check(expr);
        let valid = errors.is_empty();
        for error in errors {
            self.error(error, base);
        }
        valid.then_some(ty)
    }

    fn expressions(
        &mut self,
        text: &str,
        pos: Pos,
        quoted: bool,
        untrusted: bool,
        key: Key,
    ) -> Option<Vec<Typed>> {
        if !self.budget.spend(text.len() + 1) {
            return None;
        }
        let column = pos.col + usize::from(quoted);
        let mut offset = 0;
        let mut found = Vec::new();
        while let Some(start) = from(text, offset).find("${{") {
            offset += start + 3;
            let base = Pos {
                line: pos.line,
                col: column + offset,
            };
            let mut lexer = Lexer::new(from(text, offset));
            let expr = match parse(&mut lexer) {
                Ok(expr) => expr,
                Err(error) => {
                    self.error(error, base);
                    return None;
                }
            };
            let ty = self.semantics(&expr, base, untrusted, key)?;
            found.push(Typed {
                ty,
                pos: Pos {
                    line: base.line,
                    col: base.col - 3,
                },
            });
            offset += lexer.offset();
        }
        Some(found)
    }

    fn template(&mut self, text: &Text, untrusted: bool, key: Key) -> Vec<Typed> {
        let found = self
            .expressions(&text.value, text.pos, text.quoted, untrusted, key)
            .unwrap_or_default();
        for typed in &found {
            if matches!(typed.ty, Ty::Object(_) | Ty::Array(_) | Ty::Null) {
                self.out.add(
                    typed.pos,
                    format!(
                        "object, array, and null values should not be evaluated in template with ${{{{ }}}} but evaluating the value of type {}",
                        typed.ty
                    ),
                );
            }
        }
        found
    }

    fn string(&mut self, text: Option<&Text>, key: Key) -> Vec<Typed> {
        text.map_or_default(|text| self.template(text, false, key))
    }

    fn strings<'t>(&mut self, texts: impl IntoIterator<Item = &'t Text>, key: Key) {
        for text in texts {
            _ = self.template(text, false, key);
        }
    }

    fn single(&mut self, text: Option<&Text>, what: &str, key: Key) -> Option<Ty> {
        let text = text?;
        let mut found = self.expressions(&text.value, text.pos, text.quoted, false, key)?;
        if found.len() == 1 {
            return found.pop().map(|typed| typed.ty);
        }
        self.out.add(
            text.pos,
            format!(
                "one ${{{{ }}}} expression should be included in {} value but got {} expressions",
                quote(what),
                found.len()
            ),
        );
        None
    }

    fn expect(&mut self, text: Option<&Text>, what: &str, kind: &str, key: Key) -> Option<Ty> {
        let ty = self.single(text, what, key)?;
        self.expect_type(ty, text?.pos, what, kind)
    }

    fn expect_type(&mut self, ty: Ty, pos: Pos, what: &str, kind: &str) -> Option<Ty> {
        let expected = match &ty {
            Ty::Any => true,
            Ty::Object(_) => kind == "object",
            Ty::Array(_) => kind == "array",
            Ty::Number => kind == "number",
            _ => false,
        };
        if expected {
            return Some(ty);
        }
        self.out.add(
            pos,
            format!(
                "type of expression at {} must be {kind} but found type {ty}",
                quote(what)
            ),
        );
        None
    }

    fn flag(&mut self, flag: Option<&Flag>, key: Key) {
        let Some(text) = flag.and_then(|flag| flag.expression.as_ref()) else {
            return;
        };
        match self.single(Some(text), "bool value", key) {
            None | Some(Ty::Bool | Ty::Any) => {}
            Some(ty) => self.out.add(
                text.pos,
                format!("type of expression must be bool but found type {ty}"),
            ),
        }
    }

    fn number(&mut self, number: Option<&Number>, what: &str, key: Key) {
        let text = number.and_then(|number| number.expression.as_ref());
        _ = self.expect(text, what, "number", key);
    }

    fn env(&mut self, env: Option<&Env>, key: Key) {
        match env {
            None => {}
            Some(Env::Vars(variables)) => {
                for variable in variables.values() {
                    self.strings([&variable.name, &variable.value], key);
                }
            }
            Some(Env::Expression(text)) => {
                _ = self.expect(text.as_ref(), "env", "object", key);
            }
        }
    }

    fn container(&mut self, container: &Container) {
        _ = self.string(container.image.as_ref(), Key::Job);
        if let Some(credentials) = &container.credentials {
            let key = Key::Credentials;
            if credentials.expression.is_some() {
                let text = credentials.expression.as_ref();
                _ = self.expect(text, "credentials", "object", key);
            } else {
                _ = self.string(credentials.username.as_ref(), key);
                _ = self.string(credentials.password.as_ref(), key);
            }
        }
        self.env(container.env.as_ref(), Key::ContainerEnv);
        self.strings(&container.ports, Key::Job);
        _ = self.string(container.options.as_ref(), Key::Job);
    }

    fn concurrency(&mut self, concurrency: Option<&Concurrency>, key: Key) {
        if let Some(concurrency) = concurrency {
            _ = self.string(concurrency.group.as_ref(), key);
            self.flag(concurrency.cancel_in_progress.as_ref(), key);
        }
    }

    fn defaults(&mut self, defaults: Option<&DefaultsRun>, key: Key) {
        if let Some(defaults) = defaults {
            _ = self.string(defaults.shell.as_ref(), key);
            _ = self.string(defaults.working_directory.as_ref(), key);
        }
    }

    fn condition(&mut self, text: Option<&Text>, key: Key) {
        let Some(text) = text else {
            return;
        };
        let ty = if text.contains_expression() {
            let mut found = self.string(Some(text), key);
            if found.len() != 1 || !text.is_expression_assigned() {
                return;
            }
            found.pop().map(|typed| typed.ty)
        } else {
            let source = format!("{}}}}}", text.value);
            match parse(&mut Lexer::new(&source)) {
                Ok(expr) => self.semantics(&expr, text.pos, false, key),
                Err(error) => return self.error(error, text.pos),
            }
        };
        if let Some(ty) = ty.filter(|ty| !Ty::Bool.assignable(ty)) {
            self.out.add(
                text.pos,
                format!(
                    "\"if\" condition should be type \"bool\" but got type {}",
                    quote(&ty.to_string())
                ),
            );
        }
    }

    fn webhook(&mut self, event: &WebhookEvent) {
        self.strings(&event.types, Key::Any);
        for filter in [
            &event.branches,
            &event.branches_ignore,
            &event.tags,
            &event.tags_ignore,
            &event.paths,
            &event.paths_ignore,
        ] {
            let values = filter.as_ref().map_or(&[][..], |f: &Filter| &f.values);
            self.strings(values, Key::Any);
        }
        self.strings(&event.workflows, Key::Any);
    }

    fn dispatch(&mut self, event: &DispatchEvent) {
        let mut inputs = ObjectTy::default();
        for (id, input) in &event.inputs {
            _ = self.string(input.description.as_ref(), Key::Any);
            _ = self.string(input.default.as_ref(), Key::Any);
            self.flag(input.required.as_ref(), Key::Any);
            self.strings(&input.options, Key::Any);
            let ty = match input.kind {
                InputType::Boolean => Ty::Bool,
                InputType::Number => Ty::Number,
                InputType::String | InputType::Choice | InputType::Environment => Ty::String,
                InputType::None => Ty::Any,
            };
            _ = inputs.props.insert(id.clone(), ty);
        }
        self.types.dispatch_inputs = Some(Arc::new(inputs));
    }

    fn call_event(&mut self, event: &CallEvent) {
        self.types.inputs = Some(Arc::default());
        for (id, input) in &event.inputs {
            _ = self.string(input.description.as_ref(), Key::Any);
            let default = input.default.as_ref();
            let found = self.string(default, Key::CallInputDefault);
            let (ty, kind) = match input.kind {
                InputType::String => (Ty::String, ""),
                InputType::Boolean => (Ty::Bool, "bool"),
                InputType::Number => (Ty::Number, "number"),
                _ => (Ty::Any, ""),
            };
            if let ([typed], Some(default)) = (found.as_slice(), default)
                && !kind.is_empty()
                && default.is_expression_assigned()
                && !matches!(typed.ty, Ty::Any)
                && typed.ty.to_string() != kind
            {
                self.out.add(
                    default.pos,
                    format!(
                        "type of input {} must be {kind} but found type {}",
                        quote(&input.name.value),
                        typed.ty
                    ),
                );
            }
            set(&mut self.types.inputs, id, ty);
        }
        if let Some(secrets) = &event.secrets {
            for secret in secrets.values() {
                _ = self.string(secret.description.as_ref(), Key::Any);
            }
            self.types.secrets = Some(Arc::new(strings(secrets.keys())));
        }
        for output in event.outputs.values() {
            _ = self.string(output.description.as_ref(), Key::Any);
        }
    }

    fn call_outputs(&mut self, outputs: &Map<CallOutput>, jobs: &Map<Job>) {
        if outputs.is_empty() || jobs.is_empty() {
            return;
        }
        let types = jobs.iter().map(|(id, job)| {
            let outputs = if job.call.is_some() {
                ObjectTy::loose()
            } else {
                strings(job.outputs.keys())
            };
            let job = ObjectTy::strict([("outputs", Ty::object(outputs))]);
            (id.as_str(), Ty::object(job))
        });
        self.types.jobs = Some(Arc::new(ObjectTy::strict(types)));
        for output in outputs.values() {
            _ = self.string(output.value.as_ref(), Key::CallOutputValue);
        }
    }

    fn call(&mut self, cx: &mut Context<'_>, call: &WorkflowCall) {
        let Some(uses) = &call.uses else {
            return;
        };
        _ = self.string(Some(uses), Key::Any);
        let workflow = cx.workflows.find(&uses.value).unwrap_or_else(|message| {
            self.out.add(uses.pos, message);
            None
        });
        for (id, given) in &call.inputs {
            let found = self.string(Some(&given.value), Key::Job);
            let input = workflow.as_ref().and_then(|w| w.inputs.get(id));
            let Some(input) = input.filter(|input| !matches!(input.ty, Ty::Any)) else {
                continue;
            };
            let ty = match found.as_slice() {
                [] => literal_type(&given.value.value),
                [typed] if given.value.is_expression_assigned() => typed.ty.clone(),
                _ => Ty::String,
            };
            if !input.ty.assignable(&ty) {
                self.out.add(
                    given.value.pos,
                    format!(
                        "input {} is typed as {} by reusable workflow {}. {ty} value cannot be assigned",
                        quote(&input.name),
                        input.ty,
                        quote(&uses.value)
                    ),
                );
            }
        }
        self.strings(call.secrets.values().map(|s| &s.value), Key::JobSecrets);
    }

    fn needs(&mut self, cx: &mut Context<'_>, job: &Job) -> ObjectTy {
        let mut needs = ObjectTy::default();
        let jobs = cx.workflow.jobs.as_ref();
        for need in &job.needs {
            let id = need.value.to_lowercase();
            if *id == *job.id.value || needs.props.contains_key(&id) {
                continue;
            }
            let Some(needed) = jobs.and_then(|jobs| jobs.get(&id)) else {
                continue;
            };
            let outputs = needed.call.as_ref().map_or_else(
                || strings(needed.outputs.keys()),
                |call| self.called_outputs(cx, call),
            );
            _ = self.budget.spend(outputs.props.len());
            let ty = ObjectTy::strict([("outputs", Ty::object(outputs)), ("result", Ty::String)]);
            _ = needs.props.insert(id, Ty::object(ty));
        }
        needs
    }

    fn called_outputs(&mut self, cx: &mut Context<'_>, call: &WorkflowCall) -> ObjectTy {
        let Some(uses) = &call.uses else {
            return any_strings();
        };
        match cx.workflows.find(&uses.value) {
            Ok(Some(workflow)) => strings(&workflow.outputs),
            Ok(None) => any_strings(),
            Err(message) => {
                self.out.add(uses.pos, message);
                any_strings()
            }
        }
    }

    fn step_outputs(&mut self, cx: &mut Context<'_>, uses: Option<&Text>) -> ObjectTy {
        let Some(uses) = uses else {
            return any_strings();
        };
        let spec = &*uses.value;
        if spec.starts_with("./") {
            return match cx.actions.find(spec) {
                Ok(Some((action, _))) => output_types(&action.interface),
                Ok(None) => any_strings(),
                Err(message) => {
                    self.out.add(uses.pos, message);
                    any_strings()
                }
            };
        }
        if spec.starts_with("actions/github-script@") {
            return ObjectTy::loose();
        }
        match popular_action(spec) {
            Some(Popular::Current(interface)) => output_types(&interface),
            _ => any_strings(),
        }
    }

    fn raw(&mut self, raw: &Rc<Raw>) -> Ty {
        if Rc::strong_count(raw) == 1 {
            return self.fresh_raw(raw);
        }
        let key = Rc::as_ptr(raw);
        if let Some(known) = self.known(raw.dynamic).get(&key) {
            return known.clone().fresh(self.budget);
        }
        let ty = self.fresh_raw(raw);
        let copy = ty.fresh(self.budget);
        _ = self.known(raw.dynamic).insert(key, copy);
        ty
    }

    const fn known(&mut self, dynamic: bool) -> &mut HashMap<*const Raw, Ty> {
        if dynamic {
            &mut self.types.dynamic
        } else {
            &mut self.types.fixed
        }
    }

    fn fresh_raw(&mut self, raw: &Raw) -> Ty {
        match &raw.kind {
            RawKind::Object(props) => {
                let props: Vec<(&str, Ty)> = props
                    .iter()
                    .map(|(name, value)| (name.as_str(), self.raw(value)))
                    .collect();
                Ty::object(ObjectTy::strict(props))
            }
            RawKind::Array(items) => {
                let mut elem: Option<Ty> = None;
                for item in items {
                    let ty = self.raw(item);
                    match &mut elem {
                        Some(elem) => elem.absorb(&ty),
                        None => elem = Some(ty),
                    }
                }
                Ty::array(elem.unwrap_or(Ty::Any), false)
            }
            RawKind::Scalar(text) => {
                let found = self.expressions(text, raw.pos, false, false, Key::JobStrategy);
                if !is_expression_assigned(text) {
                    return literal_type(text);
                }
                match found.unwrap_or_default().as_slice() {
                    [typed] => typed.ty.clone(),
                    _ => Ty::Any,
                }
            }
        }
    }

    fn row(&mut self, row: &MatrixRow) -> Ty {
        let row = match (&row.expression, &row.list) {
            (Some(text), _) => self.expect(Some(text), "matrix row", "array", Key::JobStrategy),
            (None, Some(list)) => Some(self.raw(list)),
            (None, None) => None,
        };
        match row {
            Some(Ty::Array(array)) => array.elem.clone(),
            _ => Ty::Any,
        }
    }

    fn matrix_expression(&mut self, text: &Text) -> ObjectTy {
        let Some(Ty::Object(object)) =
            self.expect(Some(text), "matrix", "object", Key::JobStrategy)
        else {
            return ObjectTy::loose();
        };
        let mut matrix = object.as_ref().clone();
        if let Some(Ty::Array(include)) = matrix.props.remove("include")
            && let Ty::Object(included) = &include.elem
        {
            for (name, ty) in &included.props {
                let merged = matrix
                    .props
                    .get(name)
                    .map_or_else(|| ty.clone(), |own| own.merge(ty));
                _ = matrix.props.insert(name.clone(), merged);
            }
        }
        _ = matrix.props.remove("exclude");
        matrix
    }

    fn exclude(&mut self, matrix: &Matrix) {
        let Some(exclude) = &matrix.exclude else {
            return;
        };
        let key = Key::JobStrategy;
        if let Some(text) = &exclude.expression {
            if let Some(Ty::Array(array)) = self.expect(Some(text), "exclude", "array", key) {
                _ = self.expect_type(array.elem.clone(), text.pos, "exclude", "object");
            }
            return;
        }
        for combination in &exclude.combinations {
            match combination {
                MatrixCombination::Expression(text) => {
                    _ = self.expect(Some(text), "exclude", "object", key);
                }
                MatrixCombination::Assigns(assigns) => {
                    for assign in assigns.values() {
                        _ = self.raw(&assign.value);
                    }
                }
            }
        }
    }

    fn matrix(&mut self, matrix: &Matrix) -> ObjectTy {
        if let Some(text) = &matrix.expression {
            return self.matrix_expression(text);
        }
        self.exclude(matrix);
        let mut types = ObjectTy::default();
        for (name, row) in &matrix.rows {
            let ty = self.row(row);
            _ = types.props.insert(name.clone(), ty);
        }
        let Some(include) = &matrix.include else {
            return types;
        };
        if let Some(text) = &include.expression {
            let ty = self.single(Some(text), "include", Key::JobStrategy);
            if let Some(Ty::Array(array)) = ty
                && let Ty::Object(merged) = Ty::object(types).merge(&array.elem)
            {
                return merged.as_ref().clone();
            }
            return ObjectTy::loose();
        }
        for combination in &include.combinations {
            let MatrixCombination::Assigns(assigns) = combination else {
                continue;
            };
            for (name, assign) in assigns {
                let ty = self.raw(&assign.value);
                if let Some(own) = types.props.get_mut(name) {
                    own.absorb(&ty);
                } else {
                    _ = types.props.insert(name.clone(), ty);
                }
            }
        }
        types
    }

    fn runner(&mut self, job: &Job) {
        let Some(runner) = &job.runs_on else {
            return;
        };
        if let Some(text) = &runner.labels_expression {
            match self.single(
                Some(text),
                "runner label at \"runs-on\" section",
                Key::Job,
            ) {
                None | Some(Ty::Array(_) | Ty::String | Ty::Any) => {}
                Some(ty) => self.out.add(
                    text.pos,
                    format!(
                        "type of expression at \"runs-on\" must be string or array but found type {}",
                        quote(&ty.to_string())
                    ),
                ),
            }
        } else {
            self.strings(&runner.labels, Key::Job);
        }
        _ = self.string(runner.group.as_ref(), Key::Job);
    }

    fn job(&mut self, cx: &mut Context<'_>, job: &Job) {
        self.types.needs = Some(Arc::new(self.needs(cx, job)));
        let strategy = job.strategy.as_ref();
        if let Some(matrix) = strategy.and_then(|s| s.matrix.as_ref()) {
            self.types.matrix = Some(Arc::new(self.matrix(matrix)));
        }
        _ = self.string(job.name.as_ref(), Key::Job);
        self.strings(&job.needs, Key::Any);
        self.runner(job);
        self.concurrency(job.concurrency.as_ref(), Key::Job);
        self.env(job.env.as_ref(), Key::JobEnv);
        self.defaults(job.defaults.as_ref(), Key::JobDefaults);
        self.condition(job.condition.as_ref(), Key::JobIf);
        if let Some(strategy) = strategy {
            self.flag(strategy.fail_fast.as_ref(), Key::JobStrategy);
            let parallel = strategy.max_parallel.as_ref();
            self.number(parallel, "integer value", Key::JobStrategy);
        }
        self.flag(job.continue_on_error.as_ref(), Key::Job);
        self.number(job.timeout_minutes.as_ref(), "float number value", Key::Job);
        if let Some(container) = &job.container {
            self.container(container);
        }
        match &job.services {
            None => {}
            Some(Services::Expression(text)) => {
                _ = self.expect(Some(text), "services", "object", Key::Job);
            }
            Some(Services::Items(services)) => {
                for service in services.values() {
                    self.container(&service.container);
                }
            }
        }
        if let Some(call) = &job.call {
            self.call(cx, call);
        }
        let snapshot = job.snapshot.as_ref();
        self.condition(snapshot.and_then(|s| s.condition.as_ref()), Key::SnapshotIf);
        self.types.steps = Some(Arc::default());
    }

    fn step(&mut self, cx: &mut Context<'_>, step: &Step) {
        _ = self.string(step.name.as_ref(), Key::Step);
        self.condition(step.condition.as_ref(), Key::StepIf);
        let mut used = None;
        match &step.exec {
            Some(Exec::Run(run)) => {
                if let Some(script) = &run.run {
                    _ = self.template(script, true, Key::Step);
                }
                _ = self.string(run.shell.as_ref(), Key::Any);
                _ = self.string(run.working_directory.as_ref(), Key::Step);
            }
            Some(Exec::Action(action)) => {
                used = action.uses.as_ref();
                _ = self.string(used, Key::Any);
                let runs_script =
                    used.is_some_and(|uses| uses.value.starts_with("actions/github-script@"));
                for (name, input) in &action.inputs {
                    let untrusted = runs_script && name == "script";
                    _ = self.template(&input.value, untrusted, Key::Step);
                }
                _ = self.string(action.entrypoint.as_ref(), Key::Step);
                _ = self.string(action.args.as_ref(), Key::Step);
            }
            None => {}
        }
        self.env(step.env.as_ref(), Key::Step);
        self.flag(step.continue_on_error.as_ref(), Key::Step);
        let timeout = step.timeout_minutes.as_ref();
        self.number(timeout, "float number value", Key::Step);
        let Some(id) = &step.id else {
            return;
        };
        if id.contains_expression() {
            _ = self.string(Some(id), Key::Any);
            let steps = self.types.steps.get_or_insert_with(Arc::default);
            Arc::make_mut(steps).mapped = Some(Ty::Any);
        }
        let outputs = self.step_outputs(cx, used);
        let ty = ObjectTy::strict([
            ("outputs", Ty::object(outputs)),
            ("conclusion", Ty::String),
            ("outcome", Ty::String),
        ]);
        set(
            &mut self.types.steps,
            &id.value.to_lowercase(),
            Ty::object(ty),
        );
    }
}

impl Expressions {
    const fn checker<'c>(&'c mut self, cx: &Context<'c>, out: &'c mut Reports) -> Checker<'c> {
        Checker {
            types: self,
            config: cx.config,
            budget: cx.budget,
            out,
        }
    }
}

impl<'a> Rule<'a> for Expressions {
    fn workflow_pre(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        let workflow = cx.workflow;
        let mut checker = self.checker(cx, out);
        _ = checker.string(workflow.name.as_ref(), Key::Any);
        for event in workflow.events() {
            match event {
                Event::Webhook(event) => checker.webhook(event),
                Event::Schedule(entries) => {
                    for entry in entries {
                        _ = checker.string(Some(&entry.cron), Key::Any);
                        _ = checker.string(entry.timezone.as_ref(), Key::Any);
                    }
                }
                Event::Dispatch(event) => checker.dispatch(event),
                Event::RepositoryDispatch(types) => checker.strings(types, Key::Any),
                Event::Call(event) => checker.call_event(event),
                Event::ImageVersion(event) => {
                    checker.strings(&event.names, Key::Any);
                    checker.strings(&event.versions, Key::Any);
                }
            }
        }
        _ = checker.string(workflow.run_name.as_ref(), Key::RunName);
        checker.env(workflow.env.as_ref(), Key::Env);
        checker.defaults(workflow.defaults.as_ref(), Key::Any);
        checker.concurrency(workflow.concurrency.as_ref(), Key::Concurrency);
    }

    fn job_pre(&mut self, cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        self.checker(cx, out).job(cx, job);
    }

    fn step(&mut self, cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        self.checker(cx, out).step(cx, step);
    }

    fn job_post(&mut self, cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let mut checker = self.checker(cx, out);
        if let Some(environment) = &job.environment {
            _ = checker.string(environment.name.as_ref(), Key::Job);
            _ = checker.string(environment.url.as_ref(), Key::JobEnvironmentUrl);
            checker.flag(environment.deployment.as_ref(), Key::Job);
        }
        checker.strings(job.outputs.values().map(|o| &o.value), Key::JobOutputs);
        self.dynamic.clear();
        self.matrix = None;
        self.steps = None;
        self.needs = None;
    }

    fn workflow_post(&mut self, cx: &mut Context<'a>, out: &mut Reports) {
        let workflow = cx.workflow;
        let call = workflow.events().iter().find_map(|event| match event {
            Event::Call(event) => Some(event),
            _ => None,
        });
        if let (Some(call), Some(jobs)) = (call, &workflow.jobs) {
            self.checker(cx, out).call_outputs(&call.outputs, jobs);
        }
    }
}
