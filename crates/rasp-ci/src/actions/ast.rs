use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher as _;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;

use super::go;

pub(crate) type Map<T> = IndexMap<String, T>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Pos {
    pub(crate) line: usize,
    pub(crate) col: usize,
}

impl std::fmt::Display for Pos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line:{},col:{}", self.line, self.col)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Text {
    pub(crate) value: Arc<str>,
    pub(crate) quoted: bool,
    pub(crate) pos: Pos,
}

pub(crate) fn contains_expression(text: &str) -> bool {
    text.find("${{")
        .is_some_and(|start| text.find("}}").is_some_and(|end| start < end))
}

pub(crate) fn is_expression_assigned(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("${{") && text.ends_with("}}") && text.matches("${{").count() == 1
}

impl Text {
    pub(crate) fn contains_expression(&self) -> bool {
        contains_expression(&self.value)
    }

    pub(crate) fn is_expression_assigned(&self) -> bool {
        is_expression_assigned(&self.value)
    }
}

#[derive(Debug)]
pub(crate) struct Flag {
    pub(crate) value: bool,
    pub(crate) expression: Option<Text>,
}

#[derive(Debug)]
pub(crate) struct Number {
    pub(crate) value: f64,
    pub(crate) expression: Option<Text>,
}

#[derive(Debug)]
pub(crate) enum Event {
    Webhook(Box<WebhookEvent>),
    Schedule(Vec<ScheduleEntry>),
    Dispatch(DispatchEvent),
    RepositoryDispatch(Vec<Text>),
    Call(CallEvent),
    ImageVersion(ImageVersionEvent),
}

#[derive(Debug)]
pub(crate) struct Filter {
    pub(crate) name: Text,
    pub(crate) values: Vec<Text>,
}

#[derive(Debug)]
pub(crate) struct WebhookEvent {
    pub(crate) hook: Text,
    pub(crate) types: Vec<Text>,
    pub(crate) branches: Option<Filter>,
    pub(crate) branches_ignore: Option<Filter>,
    pub(crate) tags: Option<Filter>,
    pub(crate) tags_ignore: Option<Filter>,
    pub(crate) paths: Option<Filter>,
    pub(crate) paths_ignore: Option<Filter>,
    pub(crate) workflows: Vec<Text>,
}

impl WebhookEvent {
    pub(crate) const fn new(hook: Text) -> Self {
        Self {
            hook,
            types: Vec::new(),
            branches: None,
            branches_ignore: None,
            tags: None,
            tags_ignore: None,
            paths: None,
            paths_ignore: None,
            workflows: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ScheduleEntry {
    pub(crate) cron: Text,
    pub(crate) timezone: Option<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputType {
    None,
    String,
    Number,
    Boolean,
    Choice,
    Environment,
}

#[derive(Debug)]
pub(crate) struct DispatchInput {
    pub(crate) name: Text,
    pub(crate) description: Option<Text>,
    pub(crate) required: Option<Flag>,
    pub(crate) default: Option<Text>,
    pub(crate) kind: InputType,
    pub(crate) options: Vec<Text>,
}

#[derive(Debug)]
pub(crate) struct DispatchEvent {
    pub(crate) inputs: Map<DispatchInput>,
    pub(crate) pos: Pos,
}

#[derive(Debug)]
pub(crate) struct CallInput {
    pub(crate) name: Text,
    pub(crate) description: Option<Text>,
    pub(crate) default: Option<Text>,
    pub(crate) required: bool,
    pub(crate) kind: InputType,
}

#[derive(Debug)]
pub(crate) struct CallSecret {
    pub(crate) name: Text,
    pub(crate) description: Option<Text>,
    pub(crate) required: bool,
}

#[derive(Debug)]
pub(crate) struct CallOutput {
    pub(crate) name: Text,
    pub(crate) description: Option<Text>,
    pub(crate) value: Option<Text>,
}

#[derive(Debug, Default)]
pub(crate) struct CallEvent {
    pub(crate) inputs: Map<CallInput>,
    pub(crate) secrets: Option<Map<CallSecret>>,
    pub(crate) outputs: Map<CallOutput>,
}

#[derive(Debug, Default)]
pub(crate) struct ImageVersionEvent {
    pub(crate) names: Vec<Text>,
    pub(crate) versions: Vec<Text>,
}

#[derive(Debug)]
pub(crate) struct Named {
    pub(crate) name: Text,
    pub(crate) value: Text,
}

#[derive(Debug)]
pub(crate) enum Permissions {
    All(Text),
    Scopes(Map<Named>),
}

#[derive(Debug, Default)]
pub(crate) struct DefaultsRun {
    pub(crate) shell: Option<Text>,
    pub(crate) working_directory: Option<Text>,
}

#[derive(Debug, Default)]
pub(crate) struct Concurrency {
    pub(crate) group: Option<Text>,
    pub(crate) cancel_in_progress: Option<Flag>,
}

#[derive(Debug, Default)]
pub(crate) struct Environment {
    pub(crate) name: Option<Text>,
    pub(crate) url: Option<Text>,
    pub(crate) deployment: Option<Flag>,
}

#[derive(Debug)]
pub(crate) struct ExecRun {
    pub(crate) run: Option<Text>,
    pub(crate) shell: Option<Text>,
    pub(crate) working_directory: Option<Text>,
    pub(crate) run_pos: Pos,
}

#[derive(Debug, Default)]
pub(crate) struct ExecAction {
    pub(crate) uses: Option<Text>,
    pub(crate) inputs: Map<Named>,
    pub(crate) entrypoint: Option<Text>,
    pub(crate) args: Option<Text>,
}

#[derive(Debug)]
pub(crate) enum Exec {
    Run(ExecRun),
    Action(ExecAction),
}

#[derive(Debug)]
pub(crate) enum RawKind {
    Object(Map<Rc<Raw>>),
    Array(Vec<Rc<Raw>>),
    Scalar(Arc<str>),
}

#[derive(Debug)]
pub(crate) struct Raw {
    pub(crate) kind: RawKind,
    pub(crate) pos: Pos,
    pub(crate) hash: u64,
    pub(crate) weight: usize,
    pub(crate) dynamic: bool,
}

fn hash_of(value: impl std::hash::Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

impl Raw {
    pub(crate) fn new(kind: RawKind, pos: Pos) -> Self {
        let mut hash = 0_u64;
        let mut weight = 1_usize;
        let mut dynamic = false;
        match &kind {
            RawKind::Object(props) => {
                for (key, value) in props {
                    hash = hash.wrapping_add(hash_of((key, value.hash)));
                    weight = weight.saturating_add(value.weight);
                    dynamic |= value.dynamic;
                }
            }
            RawKind::Array(items) => {
                let mut hasher = DefaultHasher::new();
                for value in items {
                    hasher.write_u64(value.hash);
                    weight = weight.saturating_add(value.weight);
                    dynamic |= value.dynamic;
                }
                hash = hasher.finish();
            }
            RawKind::Scalar(text) => {
                hash = hash_of(text);
                weight += text.len().div_euclid(16);
                dynamic = text.contains("${{");
            }
        }
        Self {
            kind,
            pos,
            hash,
            weight,
            dynamic,
        }
    }

    pub(crate) fn items(&self) -> &[Rc<Self>] {
        match &self.kind {
            RawKind::Array(items) => items,
            RawKind::Object(_) | RawKind::Scalar(_) => &[],
        }
    }

    pub(crate) fn equals(&self, other: &Self) -> bool {
        if std::ptr::eq(self, other) {
            return true;
        }
        if self.hash != other.hash {
            return false;
        }
        match (&self.kind, &other.kind) {
            (RawKind::Object(left), RawKind::Object(right)) => {
                left.len() == right.len()
                    && left
                        .iter()
                        .all(|(key, value)| right.get(key).is_some_and(|other| value.equals(other)))
            }
            (RawKind::Array(left), RawKind::Array(right)) => {
                left.len() == right.len() && left.iter().zip(right).all(|(l, r)| l.equals(r))
            }
            (RawKind::Scalar(left), RawKind::Scalar(right)) => left == right,
            _ => false,
        }
    }
}

impl std::fmt::Display for Raw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            RawKind::Object(props) => {
                let mut items: Vec<String> = props
                    .iter()
                    .map(|(key, value)| format!("{}: {value}", go::quote(key)))
                    .collect();
                items.sort();
                write!(f, "{{{}}}", items.join(", "))
            }
            RawKind::Array(items) => {
                let items: Vec<String> = items.iter().map(ToString::to_string).collect();
                write!(f, "[{}]", items.join(", "))
            }
            RawKind::Scalar(value) => f.write_str(&go::quote(value)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct MatrixRow {
    pub(crate) name: Option<Text>,
    pub(crate) list: Option<Rc<Raw>>,
    pub(crate) expression: Option<Text>,
}

impl MatrixRow {
    pub(crate) fn values(&self) -> &[Rc<Raw>] {
        self.list.as_ref().map_or(&[], |list| list.items())
    }
}

#[derive(Debug)]
pub(crate) struct MatrixAssign {
    pub(crate) key: Text,
    pub(crate) value: Rc<Raw>,
}

#[derive(Debug)]
pub(crate) enum MatrixCombination {
    Expression(Text),
    Assigns(Map<MatrixAssign>),
}

#[derive(Debug, Default)]
pub(crate) struct MatrixCombinations {
    pub(crate) combinations: Vec<MatrixCombination>,
    pub(crate) expression: Option<Text>,
}

impl MatrixCombinations {
    pub(crate) fn contains_expression(&self) -> bool {
        self.expression.is_some()
            || self
                .combinations
                .iter()
                .any(|c| matches!(c, MatrixCombination::Expression(_)))
    }
}

#[derive(Debug)]
pub(crate) struct Matrix {
    pub(crate) rows: Map<MatrixRow>,
    pub(crate) include: Option<MatrixCombinations>,
    pub(crate) exclude: Option<MatrixCombinations>,
    pub(crate) expression: Option<Text>,
    pub(crate) pos: Pos,
}

#[derive(Debug, Default)]
pub(crate) struct Strategy {
    pub(crate) matrix: Option<Matrix>,
    pub(crate) fail_fast: Option<Flag>,
    pub(crate) max_parallel: Option<Number>,
}

#[derive(Debug)]
pub(crate) enum Env {
    Vars(Map<Named>),
    Expression(Option<Text>),
}

#[derive(Debug)]
pub(crate) struct Step {
    pub(crate) id: Option<Text>,
    pub(crate) condition: Option<Text>,
    pub(crate) name: Option<Text>,
    pub(crate) exec: Option<Exec>,
    pub(crate) env: Option<Env>,
    pub(crate) continue_on_error: Option<Flag>,
    pub(crate) timeout_minutes: Option<Number>,
}

#[derive(Debug, Default)]
pub(crate) struct Credentials {
    pub(crate) username: Option<Text>,
    pub(crate) password: Option<Text>,
    pub(crate) expression: Option<Text>,
}

#[derive(Debug, Default)]
pub(crate) struct Container {
    pub(crate) image: Option<Text>,
    pub(crate) credentials: Option<Credentials>,
    pub(crate) env: Option<Env>,
    pub(crate) ports: Vec<Text>,
    pub(crate) options: Option<Text>,
}

#[derive(Debug)]
pub(crate) struct Service {
    pub(crate) name: Text,
    pub(crate) container: Container,
}

#[derive(Debug)]
pub(crate) enum Services {
    Expression(Text),
    Items(Map<Service>),
}

#[derive(Debug, Default)]
pub(crate) struct Runner {
    pub(crate) labels: Vec<Text>,
    pub(crate) labels_expression: Option<Text>,
    pub(crate) group: Option<Text>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkflowCall {
    pub(crate) uses: Option<Text>,
    pub(crate) inputs: Map<Named>,
    pub(crate) secrets: Map<Named>,
    pub(crate) inherit_secrets: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Snapshot {
    pub(crate) image_name: Option<Text>,
    pub(crate) version: Option<Text>,
    pub(crate) condition: Option<Text>,
}

#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) id: Text,
    pub(crate) name: Option<Text>,
    pub(crate) needs: Vec<Text>,
    pub(crate) runs_on: Option<Runner>,
    pub(crate) permissions: Option<Permissions>,
    pub(crate) environment: Option<Environment>,
    pub(crate) concurrency: Option<Concurrency>,
    pub(crate) outputs: Map<Named>,
    pub(crate) env: Option<Env>,
    pub(crate) defaults: Option<DefaultsRun>,
    pub(crate) condition: Option<Text>,
    pub(crate) steps: Option<Vec<Step>>,
    pub(crate) timeout_minutes: Option<Number>,
    pub(crate) strategy: Option<Strategy>,
    pub(crate) continue_on_error: Option<Flag>,
    pub(crate) container: Option<Container>,
    pub(crate) services: Option<Services>,
    pub(crate) call: Option<WorkflowCall>,
    pub(crate) snapshot: Option<Snapshot>,
}

impl Job {
    pub(crate) fn new(id: Text) -> Self {
        Self {
            id,
            name: None,
            needs: Vec::new(),
            runs_on: None,
            permissions: None,
            environment: None,
            concurrency: None,
            outputs: Map::new(),
            env: None,
            defaults: None,
            condition: None,
            steps: None,
            timeout_minutes: None,
            strategy: None,
            continue_on_error: None,
            container: None,
            services: None,
            call: None,
            snapshot: None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Workflow {
    pub(crate) name: Option<Text>,
    pub(crate) run_name: Option<Text>,
    pub(crate) on: Option<Vec<Event>>,
    pub(crate) permissions: Option<Permissions>,
    pub(crate) env: Option<Env>,
    pub(crate) defaults: Option<DefaultsRun>,
    pub(crate) concurrency: Option<Concurrency>,
    pub(crate) jobs: Option<Map<Job>>,
}

impl Workflow {
    pub(crate) fn events(&self) -> &[Event] {
        self.on.as_deref().unwrap_or_default()
    }
}
