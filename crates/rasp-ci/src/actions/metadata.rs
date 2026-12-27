use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;

use super::ast::{CallEvent, InputType, Map, contains_expression};
use super::decode::{DecodeError, Decoder, Shape};
use super::expr::types::Ty;
use super::go::quote;
use super::project::{clean, describe_io_error};
use super::yaml::{Document, Kind, Node, NodeId, load};

static POPULAR_ACTIONS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("data/popular_actions.tsv")
        .lines()
        .map(|line| line.split_once('\t').unwrap_or((line, "")))
        .collect()
});

#[derive(Debug, Clone, Default)]
pub(crate) struct ActionInput {
    pub(crate) name: String,
    pub(crate) required: bool,
    pub(crate) deprecated: bool,
    pub(crate) deprecation: String,
}

#[derive(Debug, Default)]
pub(crate) struct Interface {
    pub(crate) inputs: Map<ActionInput>,
    pub(crate) outputs: Vec<String>,
    pub(crate) skip_inputs: bool,
    pub(crate) skip_outputs: bool,
}

#[derive(Debug)]
pub(crate) enum Popular {
    Current(Interface),
    Outdated,
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

pub(crate) fn popular_action(spec: &str) -> Option<Popular> {
    let line = POPULAR_ACTIONS.get(spec)?;
    let mut columns = line.split('\t');
    let flags = columns.next().unwrap_or_default();
    if flags.contains('x') {
        return Some(Popular::Outdated);
    }
    let mut items = || {
        columns
            .next()
            .unwrap_or_default()
            .split('|')
            .filter(|item| !item.is_empty())
    };
    let inputs = items()
        .map(|item| {
            let (name, deprecation) = item
                .split_once('~')
                .map_or((item, None), |(name, message)| (name, Some(message)));
            let required = name.ends_with('!');
            let name = name.trim_end_matches('!');
            let input = ActionInput {
                name: name.to_owned(),
                required,
                deprecated: deprecation.is_some(),
                deprecation: deprecation.map_or_default(unescape),
            };
            (name.to_lowercase(), input)
        })
        .collect();
    let outputs = items().map(str::to_owned).collect();
    Some(Popular::Current(Interface {
        inputs,
        outputs,
        skip_inputs: flags.contains('i'),
        skip_outputs: flags.contains('o'),
    }))
}

#[derive(Debug, Default)]
pub(crate) struct Runs {
    pub(crate) using: String,
    pub(crate) texts: Map<String>,
    pub(crate) steps: Option<usize>,
    pub(crate) args: bool,
    pub(crate) env: bool,
}

impl Runs {
    pub(crate) fn text(&self, name: &str) -> &str {
        self.texts.get(name).map_or("", String::as_str)
    }
}

#[derive(Debug, Default)]
pub(crate) struct LocalAction {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) interface: Interface,
    pub(crate) runs: Runs,
    pub(crate) icon: String,
    pub(crate) color: String,
    pub(crate) dir: PathBuf,
    pub(crate) file: PathBuf,
}

fn expected_mapping(place: &str, node: &Node) -> String {
    format!(
        "yaml: {place} must be mapping node but {} node was found at line:{}, col:{}",
        node.kind.name(),
        node.pos.line,
        node.pos.col
    )
}

struct InputFields {
    required: bool,
    has_default: bool,
    kind: String,
    deprecation: String,
}

fn input_fields(
    document: &Document,
    id: NodeId,
    go_type: &str,
) -> Result<InputFields, DecodeError> {
    let action = go_type == "actionlint.actionInputMetadata";
    let mut fields = InputFields {
        required: false,
        has_default: false,
        kind: String::new(),
        deprecation: String::new(),
    };
    let mut decoder = Decoder::new(document);
    for (name, value) in decoder.entries(id, go_type)? {
        match name.as_str() {
            "required" => fields.required = decoder.boolean(value)?,
            "default" => fields.has_default = decoder.string(value)?.is_some(),
            "type" if !action => fields.kind = decoder.text(value)?,
            "deprecationMessage" if action => fields.deprecation = decoder.text(value)?,
            _ => {}
        }
    }
    decoder.finish(fields)
}

fn mapping_children(
    decoder: &mut Decoder<'_>,
    id: NodeId,
    place: &str,
) -> Option<Vec<(NodeId, NodeId)>> {
    let id = decoder.resolve(id);
    let node = decoder.node(id);
    if node.is("!!null") {
        return None;
    }
    if node.kind != Kind::Mapping {
        decoder.fault(id, expected_mapping(place, node));
        return None;
    }
    Some(decoder.document.pairs(id))
}

fn action_inputs(decoder: &mut Decoder<'_>, id: NodeId) -> Map<ActionInput> {
    let owner = decoder.resolve(id);
    let mut inputs = Map::new();
    let mut unexpected = None;
    for (key, value) in mapping_children(decoder, id, "inputs").unwrap_or_default() {
        let name = decoder.node(key).value.to_string();
        let fields = input_fields(decoder.document, value, "actionlint.actionInputMetadata");
        let Some(fields) = decoder.absorb(owner, fields) else {
            return inputs;
        };
        let id = name.to_lowercase();
        if inputs.contains_key(&id) {
            decoder.fault(owner, format!("input {} is duplicated", quote(&name)));
            return inputs;
        }
        let mut deprecated = false;
        for (key, _) in decoder.document.pairs(value) {
            match &*decoder.node(key).value {
                "deprecationMessage" => deprecated = true,
                "description" | "required" | "default" => {}
                other => {
                    unexpected = Some(format!(
                        "unexpected key {} for definition of input {}",
                        quote(other),
                        quote(&name)
                    ));
                }
            }
        }
        _ = inputs.insert(
            id,
            ActionInput {
                name,
                required: fields.required && !fields.has_default,
                deprecated,
                deprecation: fields.deprecation.trim().to_owned(),
            },
        );
    }
    if let Some(message) = unexpected {
        decoder.fault(owner, message);
    }
    inputs
}

fn action_outputs(decoder: &mut Decoder<'_>, id: NodeId) -> Vec<String> {
    let owner = decoder.resolve(id);
    let mut outputs: Vec<String> = Vec::new();
    for (key, _) in mapping_children(decoder, id, "outputs").unwrap_or_default() {
        let name = &decoder.node(key).value;
        let id = name.to_lowercase();
        if outputs.contains(&id) {
            decoder.fault(owner, format!("output {} is duplicated", quote(name)));
            break;
        }
        outputs.push(id);
    }
    outputs
}

fn action_runs(decoder: &mut Decoder<'_>, id: NodeId) -> Result<Runs, DecodeError> {
    let mut runs = Runs::default();
    for (name, value) in decoder.entries(id, "actionlint.ActionMetadataRuns")? {
        match name.as_str() {
            "using" => runs.using = decoder.text(value)?,
            "main" | "pre" | "pre-if" | "post" | "post-if" | "image" | "pre-entrypoint"
            | "entrypoint" | "post-entrypoint" => {
                let text = decoder.text(value)?;
                _ = runs.texts.insert(name, text);
            }
            "steps" => runs.steps = decoder.untyped(value, Shape::List)?,
            "args" => runs.args = decoder.untyped(value, Shape::List)?.is_some(),
            "env" => runs.env = decoder.untyped(value, Shape::Map)?.is_some(),
            _ => {}
        }
    }
    Ok(runs)
}

fn body(document: &Document) -> Option<NodeId> {
    document.node(document.root).content.first().copied()
}

fn parse_action(source: &[u8]) -> Result<LocalAction, DecodeError> {
    let mut action = LocalAction::default();
    let document = load(source).map_err(|e| DecodeError::Fatal(e.describe()))?;
    let Some(document) = &document else {
        return Ok(action);
    };
    let Some(body) = body(document) else {
        return Ok(action);
    };
    let mut decoder = Decoder::new(document);
    for (name, value) in decoder.entries(body, "actionlint.ActionMetadata")? {
        match name.as_str() {
            "name" => action.name = decoder.text(value)?,
            "description" => action.description = decoder.text(value)?,
            "inputs" => action.interface.inputs = action_inputs(&mut decoder, value),
            "outputs" => action.interface.outputs = action_outputs(&mut decoder, value),
            "runs" => action.runs = action_runs(&mut decoder, value)?,
            "branding" => {
                for (name, value) in decoder.entries(value, "actionlint.ActionMetadataBranding")? {
                    match name.as_str() {
                        "icon" => action.icon = decoder.text(value)?,
                        "color" => action.color = decoder.text(value)?,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    decoder.finish(action)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Content(PathBuf, Option<Rc<[u8]>>),
    Existence(PathBuf),
}

#[derive(Debug)]
pub(crate) struct Actions<'a> {
    root: Option<&'a Path>,
    pub(crate) inputs: Vec<Input>,
    cache: HashMap<String, Option<Rc<LocalAction>>>,
}

impl<'a> Actions<'a> {
    pub(crate) fn new(root: Option<&'a Path>) -> Self {
        Self {
            root,
            inputs: Vec::new(),
            cache: HashMap::new(),
        }
    }

    pub(crate) fn find(&mut self, spec: &str) -> Result<Option<(Rc<LocalAction>, bool)>, String> {
        let Some(root) = self.root.filter(|_| spec.starts_with("./")) else {
            return Ok(None);
        };
        if let Some(action) = self.cache.get(spec) {
            return Ok(action.clone().map(|action| (action, true)));
        }
        _ = self.cache.insert(spec.to_owned(), None);
        let dir = clean(&root.join(spec));
        let found = ["action.yaml", "action.yml"].iter().find_map(|name| {
            let file = dir.join(name);
            let source = super::read_named(root, &file).ok().map(Rc::<[u8]>::from);
            self.inputs.push(Input::Content(file, source.clone()));
            source.map(|source| (name, source))
        });
        let Some((name, source)) = found else {
            return Ok(None);
        };
        let mut action = parse_action(&source).map_err(|error| {
            format!(
                "could not parse action metadata in {}: {}",
                quote(&dir.display().to_string()),
                error.describe_shortly()
            )
        })?;
        action.file = dir.join(name);
        action.dir = dir;
        let action = Rc::new(action);
        _ = self.cache.insert(spec.to_owned(), Some(Rc::clone(&action)));
        Ok(Some((action, false)))
    }
}

#[derive(Debug)]
pub(crate) struct WorkflowInput {
    pub(crate) name: String,
    pub(crate) required: bool,
    pub(crate) ty: Ty,
}

#[derive(Debug)]
pub(crate) struct WorkflowSecret {
    pub(crate) name: String,
    pub(crate) required: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ReusableWorkflow {
    pub(crate) inputs: Map<WorkflowInput>,
    pub(crate) outputs: Vec<String>,
    pub(crate) secrets: Map<WorkflowSecret>,
}

fn workflow_inputs(decoder: &mut Decoder<'_>, id: NodeId) -> Map<WorkflowInput> {
    let owner = decoder.resolve(id);
    let mut inputs = Map::new();
    let children = mapping_children(decoder, id, "on.workflow_call.inputs").unwrap_or_default();
    for (key, value) in children {
        let name = decoder.node(key).value.to_string();
        let fields = input_fields(decoder.document, value, "actionlint.metadata");
        let Some(fields) = decoder.absorb(owner, fields) else {
            return inputs;
        };
        let ty = match fields.kind.as_str() {
            "boolean" => Ty::Bool,
            "number" => Ty::Number,
            "string" => Ty::String,
            _ => Ty::Any,
        };
        _ = inputs.insert(
            name.to_lowercase(),
            WorkflowInput {
                name,
                required: fields.required && !fields.has_default,
                ty,
            },
        );
    }
    inputs
}

fn secret_required(document: &Document, id: NodeId) -> Result<bool, DecodeError> {
    let mut required = false;
    let mut decoder = Decoder::new(document);
    let entries = decoder.entries(id, "actionlint.ReusableWorkflowMetadataSecret")?;
    for (name, value) in entries {
        match name.as_str() {
            "required" => required = decoder.boolean(value)?,
            "name" => _ = decoder.string(value)?,
            _ => {}
        }
    }
    decoder.finish(required)
}

fn workflow_secrets(decoder: &mut Decoder<'_>, id: NodeId) -> Map<WorkflowSecret> {
    let owner = decoder.resolve(id);
    let mut secrets = Map::new();
    let children = mapping_children(decoder, id, "on.workflow_call.secrets").unwrap_or_default();
    for (key, value) in children {
        let name = decoder.node(key).value.to_string();
        let required = secret_required(decoder.document, value);
        let Some(required) = decoder.absorb(owner, required) else {
            return secrets;
        };
        _ = secrets.insert(name.to_lowercase(), WorkflowSecret { name, required });
    }
    secrets
}

fn parse_call(document: &Document, id: NodeId) -> Result<ReusableWorkflow, DecodeError> {
    let mut workflow = ReusableWorkflow::default();
    let mut decoder = Decoder::new(document);
    for (name, value) in decoder.entries(id, "actionlint.ReusableWorkflowMetadata")? {
        match name.as_str() {
            "inputs" => workflow.inputs = workflow_inputs(&mut decoder, value),
            "secrets" => workflow.secrets = workflow_secrets(&mut decoder, value),
            "outputs" => {
                workflow.outputs =
                    mapping_children(&mut decoder, value, "on.workflow_call.outputs")
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(key, _)| decoder.node(key).value.to_lowercase())
                        .collect();
            }
            _ => {}
        }
    }
    decoder.finish(workflow)
}

fn parse_workflow(source: &[u8]) -> Result<ReusableWorkflow, String> {
    let missing = || "\"on:\" is not found".to_owned();
    let document = load(source)
        .map_err(|e| e.describe())?
        .ok_or_else(missing)?;
    let body = body(&document).ok_or_else(missing)?;
    let mut decoder = Decoder::new(&document);
    let entries = decoder
        .entries(body, "actionlint.workflow")
        .and_then(|entries| decoder.finish(entries))
        .map_err(|e| e.describe("\n"))?;
    let on = entries
        .into_iter()
        .find_map(|(name, value)| (name == "on").then_some(value))
        .ok_or_else(missing)?;
    let node = document.node(on);
    let is_call = |id: NodeId| document.node(id).value.to_lowercase() == "workflow_call";
    match node.kind {
        Kind::Mapping => {
            let call = document
                .pairs(on)
                .into_iter()
                .find(|(key, _)| is_call(*key));
            if let Some((_, value)) = call {
                return parse_call(&document, value).map_err(|e| e.describe("\n"));
            }
        }
        Kind::Scalar if is_call(on) => return Ok(ReusableWorkflow::default()),
        Kind::Sequence if node.content.iter().any(|id| is_call(*id)) => {
            return Ok(ReusableWorkflow::default());
        }
        _ => {}
    }
    Err(format!(
        "\"workflow_call\" event trigger is not found in \"on:\" at line:{}, column:{}",
        node.pos.line, node.pos.col
    ))
}

#[derive(Debug)]
pub(crate) struct Workflows<'a> {
    root: Option<&'a Path>,
    pub(crate) inputs: Vec<Input>,
    cache: HashMap<String, Option<Rc<ReusableWorkflow>>>,
}

impl<'a> Workflows<'a> {
    pub(crate) fn new(root: Option<&'a Path>) -> Self {
        Self {
            root,
            inputs: Vec::new(),
            cache: HashMap::new(),
        }
    }

    pub(crate) fn forget(&mut self, spec: &str) {
        _ = self.cache.insert(spec.to_owned(), None);
    }

    pub(crate) fn find(&mut self, spec: &str) -> Result<Option<Rc<ReusableWorkflow>>, String> {
        let Some(root) = self
            .root
            .filter(|_| spec.starts_with("./") && !contains_expression(spec))
        else {
            return Ok(None);
        };
        if let Some(workflow) = self.cache.get(spec) {
            return Ok(workflow.clone());
        }
        self.forget(spec);
        let path = clean(&root.join(spec));
        let read = super::read_named(root, &path).map(Rc::<[u8]>::from);
        self.inputs
            .push(Input::Content(path.clone(), read.as_ref().ok().cloned()));
        let source = read.map_err(|error| {
            format!(
                "could not read reusable workflow file for {}: {}",
                quote(spec),
                describe_io_error(&error, "open", &path)
            )
        })?;
        let workflow = parse_workflow(&source).map(Rc::new).map_err(|reason| {
            format!(
                "error while parsing reusable workflow {}: {}",
                quote(spec),
                reason.replace('\n', " ")
            )
        })?;
        _ = self
            .cache
            .insert(spec.to_owned(), Some(Rc::clone(&workflow)));
        Ok(Some(workflow))
    }

    pub(crate) fn define(&mut self, path: &Path, event: &CallEvent) {
        let Some(relative) = self.root.and_then(|root| path.strip_prefix(root).ok()) else {
            return;
        };
        let parts: Vec<_> = relative.iter().map(|part| part.to_string_lossy()).collect();
        let spec = format!("./{}", parts.join("/"));
        if self.cache.contains_key(&spec) {
            return;
        }
        let inputs = event
            .inputs
            .iter()
            .map(|(id, input)| {
                let ty = match input.kind {
                    InputType::Boolean => Ty::Bool,
                    InputType::Number => Ty::Number,
                    InputType::String => Ty::String,
                    _ => Ty::Any,
                };
                let input = WorkflowInput {
                    name: input.name.value.to_string(),
                    required: input.required && input.default.is_none(),
                    ty,
                };
                (id.clone(), input)
            })
            .collect();
        let secrets = event
            .secrets
            .iter()
            .flatten()
            .map(|(id, secret)| {
                let secret = WorkflowSecret {
                    name: secret.name.value.to_string(),
                    required: secret.required,
                };
                (id.clone(), secret)
            })
            .collect();
        let workflow = ReusableWorkflow {
            inputs,
            outputs: event.outputs.keys().cloned().collect(),
            secrets,
        };
        _ = self.cache.insert(spec, Some(Rc::new(workflow)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popular_actions_are_known() {
        let Some(Popular::Current(checkout)) = popular_action("actions/checkout@v4") else {
            panic!("actions/checkout@v4 is missing");
        };
        assert!(checkout.inputs.contains_key("fetch-depth"));
        assert!(matches!(
            popular_action("actions/checkout@v1"),
            Some(Popular::Outdated)
        ));
        assert!(popular_action("someone/unknown@v1").is_none());
    }

    #[test]
    fn action_faults() {
        let error = |source: &str| {
            parse_action(source.as_bytes())
                .unwrap_err()
                .describe_shortly()
        };
        assert_eq!(
            error("inputs:\n  a:\n    typo: 1\n"),
            "line 2: unexpected key \"typo\" for definition of input \"a\""
        );
        assert_eq!(
            error("inputs: [a]\n"),
            "line 1: yaml: inputs must be mapping node but sequence node was found at line:1, col:9"
        );
        assert_eq!(
            error("runs: composite\n"),
            "line 1: cannot unmarshal !!str `composite` into actionlint.ActionMetadataRuns"
        );
    }

    #[test]
    fn reusable_workflows() {
        let workflow = parse_workflow(
            b"on:\n  workflow_call:\n    inputs:\n      A:\n        type: number\n        required: true\n    secrets:\n      token:\n",
        )
        .unwrap();
        assert!(workflow.inputs.get("a").is_some_and(|input| input.required));
        assert!(workflow.secrets.get("token").is_some_and(|s| !s.required));
        assert!(parse_workflow(b"on: push\n").is_err());
    }
}
