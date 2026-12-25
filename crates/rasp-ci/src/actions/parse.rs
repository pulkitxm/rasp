use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::ast::{
    CallEvent, CallInput, CallOutput, CallSecret, Concurrency, Container, Credentials, DefaultsRun,
    DispatchEvent, DispatchInput, Env, Environment, Event, Exec, ExecAction, ExecRun, Filter, Flag,
    ImageVersionEvent, InputType, Job, Map, Matrix, MatrixAssign, MatrixCombination,
    MatrixCombinations, MatrixRow, Named, Number, Permissions, Pos, Raw, RawKind, Runner,
    ScheduleEntry, Service, Services, Snapshot, Step, Strategy, Text, WebhookEvent, Workflow,
    WorkflowCall, is_expression_assigned,
};
use super::budget::Budget;
use super::go::{self, quote, sorted_quotes};
use super::report::{Report, Reports};
use super::yaml::{Document, Kind, MAX_DEPTH, Node, NodeId, YamlError, too_deep};

const VISIT_LIMIT: usize = 500_000;
const WEIGHT_LIMIT: usize = 1_000_000;

const COMMON_STEP_KEYS: [&str; 6] = [
    "id",
    "if",
    "name",
    "env",
    "continue-on-error",
    "timeout-minutes",
];

struct Entry {
    id: String,
    key: Text,
    value: NodeId,
}

struct Parser<'a> {
    document: &'a Document,
    reports: Reports,
    budget: &'a Budget,
    visits: usize,
    shared: HashMap<NodeId, Option<Rc<Raw>>>,
}

#[derive(Debug)]
pub(crate) struct Parsed {
    pub(crate) workflow: Workflow,
    pub(crate) reports: Vec<Report>,
}

fn text(node: &Node) -> Text {
    Text {
        value: Arc::clone(&node.value),
        quoted: node.quoted,
        pos: node.pos,
    }
}

#[derive(Default)]
struct Usage {
    used: bool,
    defined: bool,
}

#[derive(Default)]
struct Aliases {
    anchors: HashMap<NodeId, Usage>,
    depths: HashMap<NodeId, usize>,
}

fn resolve_aliases(document: &mut Document, reports: &mut Reports) -> Result<(), YamlError> {
    let mut aliases = Aliases::default();
    if aliases.resolve(document, document.root, reports) > MAX_DEPTH {
        return Err(too_deep());
    }
    let mut unused: Vec<NodeId> = aliases
        .anchors
        .into_iter()
        .filter(|(_, usage)| !usage.used)
        .map(|(id, _)| id)
        .collect();
    unused.sort_unstable();
    for id in unused {
        let node = document.node(id);
        let name = node.anchor.as_deref().unwrap_or_default();
        reports.add(
            node.pos,
            format!("anchor {} is defined but not used", quote(name)),
        );
    }
    Ok(())
}

impl Aliases {
    fn resolve(&mut self, document: &mut Document, id: NodeId, reports: &mut Reports) -> usize {
        let node = document.node(id);
        let anchored = node.anchor.as_ref().is_some_and(|name| !name.is_empty());
        let children = node.content.clone();
        if anchored {
            _ = self.anchors.insert(id, Usage::default());
        }
        let mut below = 0;
        for (index, child) in children.into_iter().enumerate() {
            let Kind::Alias(target) = document.node(child).kind else {
                below = below.max(self.resolve(document, child, reports));
                continue;
            };
            let Some(usage) = self.anchors.get_mut(&target) else {
                continue;
            };
            usage.used = true;
            if usage.defined {
                document.replace_child(id, index, target);
                below = below.max(self.depths.get(&target).copied().unwrap_or_default());
            } else {
                let anchor = document.node(target);
                reports.add(
                    document.node(child).pos,
                    format!(
                        "recursive alias {} is found. anchor was declared at line:{}, column:{}",
                        quote(anchor.anchor.as_deref().unwrap_or_default()),
                        anchor.pos.line,
                        anchor.pos.col
                    ),
                );
            }
        }
        let depth = below + 1;
        if let Some(usage) = self.anchors.get_mut(&id) {
            usage.defined = true;
            _ = self.depths.insert(id, depth);
        }
        depth
    }
}

pub(crate) fn parse(document: Option<Document>, budget: &Budget) -> Result<Parsed, YamlError> {
    let mut reports = Reports::new("syntax-check", budget);
    let Some(mut document) = document else {
        reports.add(Pos { line: 1, col: 1 }, "workflow is empty");
        return Ok(Parsed {
            workflow: Workflow::default(),
            reports: reports.items,
        });
    };
    resolve_aliases(&mut document, &mut reports)?;
    let mut parser = Parser {
        document: &document,
        reports,
        budget,
        visits: 0,
        shared: HashMap::new(),
    };
    Ok(Parsed {
        workflow: parser.workflow(),
        reports: parser.reports.items,
    })
}

impl<'a> Parser<'a> {
    fn node(&self, id: NodeId) -> &'a Node {
        self.document.node(id)
    }

    fn text(&self, node: &Node) -> Text {
        _ = self.budget.spend(node.value.len());
        text(node)
    }

    fn error(&mut self, id: NodeId, message: impl Into<String>) {
        self.reports.add(self.node(id).pos, message);
    }

    fn unexpected_key(&mut self, key: &Text, section: &str, expected: &[&str]) {
        let section = if section.contains(' ') {
            section.to_owned()
        } else {
            format!("{} section", quote(section))
        };
        let message = if let [only] = expected {
            format!(
                "expected {} key for {section} but got {}",
                quote(only),
                quote(&key.value)
            )
        } else {
            format!(
                "unexpected key {} for {section}. expected one of {}",
                quote(&key.value),
                sorted_quotes(expected)
            )
        };
        self.reports.add(key.pos, message);
    }

    fn check_not_empty(&mut self, section: &str, length: usize, id: NodeId) -> bool {
        if length == 0 {
            self.error(
                id,
                format!("{} section should not be empty", quote(section)),
            );
        }
        length > 0
    }

    fn check_sequence(&mut self, section: &str, id: NodeId, allow_empty: bool) -> bool {
        let node = self.node(id);
        if node.kind != Kind::Sequence {
            self.error(
                id,
                format!(
                    "{} section must be sequence node but got {} node with {} tag",
                    quote(section),
                    node.kind.name(),
                    quote(&node.tag)
                ),
            );
            return false;
        }
        allow_empty || self.check_not_empty(section, node.content.len(), id)
    }

    fn check_string(&mut self, id: NodeId, allow_empty: bool) -> bool {
        let node = self.node(id);
        if !node.is_scalar() {
            self.error(
                id,
                format!(
                    "expected scalar node for string value but found {} node with {} tag",
                    node.kind.name(),
                    quote(&node.tag)
                ),
            );
            return false;
        }
        if !allow_empty && node.value.is_empty() {
            self.error(id, "string should not be empty");
            return false;
        }
        true
    }

    fn expression(&mut self, id: NodeId, expecting: &str) -> Option<Text> {
        let node = self.node(id);
        if !is_expression_assigned(&node.value) {
            self.error(
                id,
                format!(
                    "expecting a single ${{{{...}}}} expression or {expecting}, but found plain text node"
                ),
            );
            return None;
        }
        Some(self.text(node))
    }

    fn maybe_expression(&self, id: NodeId) -> Option<Text> {
        let node = self.node(id);
        (node.is("!!str") && is_expression_assigned(&node.value)).then(|| self.text(node))
    }

    fn string(&mut self, id: NodeId, allow_empty: bool) -> Text {
        let node = self.node(id);
        if self.check_string(id, allow_empty) {
            self.text(node)
        } else {
            Text {
                value: Arc::from(""),
                quoted: false,
                pos: node.pos,
            }
        }
    }

    fn string_sequence(
        &mut self,
        section: &str,
        id: NodeId,
        allow_empty: bool,
        allow_element_empty: bool,
    ) -> Vec<Text> {
        if !self.check_sequence(section, id, allow_empty) || !self.visit(id) {
            return Vec::new();
        }
        self.node(id)
            .content
            .iter()
            .map(|child| self.string(*child, allow_element_empty))
            .collect()
    }

    fn string_or_sequence(&mut self, section: &str, id: NodeId) -> Vec<Text> {
        if self.node(id).is_scalar() {
            vec![self.string(id, false)]
        } else {
            self.string_sequence(section, id, false, false)
        }
    }

    fn flag(&mut self, id: NodeId) -> Option<Flag> {
        let node = self.node(id);
        if !node.is_scalar() || !(node.is("!!bool") || node.is("!!str")) {
            self.error(
                id,
                format!(
                    "expected bool value but found {} node with {} tag",
                    node.kind.name(),
                    quote(&node.tag)
                ),
            );
            return None;
        }
        let expression = if node.is("!!str") {
            self.expression(id, "boolean literal \"true\" or \"false\"")
        } else {
            None
        };
        Some(Flag {
            value: node.is("!!bool") && &*node.value == "true",
            expression,
        })
    }

    fn integer(&mut self, id: NodeId) -> Option<Number> {
        let node = self.node(id);
        if !node.is_scalar() || !(node.is("!!int") || node.is("!!str")) {
            self.error(
                id,
                format!(
                    "expected scalar node for integer value but found {} node with {} tag",
                    node.kind.name(),
                    quote(&node.tag)
                ),
            );
            return None;
        }
        if node.is("!!str") {
            let expression = self.expression(id, "integer literal")?;
            return Some(Number {
                value: 0.0,
                expression: Some(expression),
            });
        }
        if let Err(fault) = go::atoi(&node.value) {
            self.error(
                id,
                format!(
                    "invalid integer value: {}: {}",
                    quote(&node.value),
                    fault.describe("Atoi", &node.value)
                ),
            );
            return None;
        }
        Some(Number {
            value: node.value.parse().unwrap_or_default(),
            expression: None,
        })
    }

    fn float(&mut self, id: NodeId) -> Option<Number> {
        let node = self.node(id);
        let numeric = node.is("!!float") || node.is("!!int");
        if !node.is_scalar() || !(numeric || node.is("!!str")) {
            self.error(
                id,
                format!(
                    "expected scalar node for float value but found {} node with {} tag",
                    node.kind.name(),
                    quote(&node.tag)
                ),
            );
            return None;
        }
        if !numeric {
            let expression = self.expression(id, "float number literal")?;
            return Some(Number {
                value: 0.0,
                expression: Some(expression),
            });
        }
        match go::parse_float(&node.value) {
            Ok(value) => Some(Number {
                value,
                expression: None,
            }),
            Err(fault) => {
                self.error(
                    id,
                    format!(
                        "invalid float value: {}: {}",
                        quote(&node.value),
                        fault.describe("ParseFloat", &node.value)
                    ),
                );
                None
            }
        }
    }

    fn visit(&mut self, id: NodeId) -> bool {
        self.visits += self.node(id).content.len() + 1;
        if self.visits > self.document.len() * 4 + VISIT_LIMIT {
            self.budget.exhaust();
        }
        !self.budget.is_spent()
    }

    fn mapping(
        &mut self,
        place: &str,
        id: NodeId,
        allow_empty: bool,
        case_sensitive: bool,
    ) -> Vec<Entry> {
        let node = self.node(id);
        if node.is_scalar() && node.is("!!null") {
            if !allow_empty {
                self.empty_mapping(place, id);
            }
            return Vec::new();
        }
        if node.kind != Kind::Mapping {
            self.error(
                id,
                format!(
                    "{place} is {} node but mapping node is expected",
                    node.kind.name()
                ),
            );
            return Vec::new();
        }
        if !self.visit(id) {
            return Vec::new();
        }
        let mut entries: Vec<Entry> = Vec::with_capacity(node.content.len().div_ceil(2));
        let mut seen: HashMap<String, Pos> = HashMap::new();
        for (key, value) in self.document.pairs(id) {
            let key = self.string(key, false);
            if &*key.value == "<<" {
                self.reports.add(
                    key.pos,
                    "GitHub Actions does not support YAML merge key \"<<\"",
                );
                continue;
            }
            let id = if case_sensitive {
                key.value.to_string()
            } else {
                key.value.to_lowercase()
            };
            if let Some(previous) = seen.get(&id) {
                let suffix = if case_sensitive {
                    ""
                } else {
                    ". note that this key is case insensitive"
                };
                self.reports.add(
                    key.pos,
                    format!(
                        "key {} is duplicated in {place}. previously defined at {previous}{suffix}",
                        quote(&key.value)
                    ),
                );
                continue;
            }
            _ = seen.insert(id.clone(), key.pos);
            entries.push(Entry { id, key, value });
        }
        if !allow_empty && entries.is_empty() {
            self.empty_mapping(place, id);
        }
        entries
    }

    fn empty_mapping(&mut self, place: &str, id: NodeId) {
        self.error(
            id,
            format!("{place} should not be empty. please remove this section if it's unnecessary"),
        );
    }

    fn section(
        &mut self,
        section: &str,
        id: NodeId,
        allow_empty: bool,
        case_sensitive: bool,
    ) -> Vec<Entry> {
        self.mapping(
            &format!("{} section", quote(section)),
            id,
            allow_empty,
            case_sensitive,
        )
    }

    fn named(&mut self, section: &str, id: NodeId, allow_empty: bool) -> Map<Named> {
        self.section(section, id, allow_empty, false)
            .into_iter()
            .map(|entry| {
                let value = self.string(entry.value, true);
                (
                    entry.id,
                    Named {
                        name: entry.key,
                        value,
                    },
                )
            })
            .collect()
    }

    fn schedule(&mut self, id: NodeId) -> Option<Event> {
        const PLACE: &str = "element of \"schedule\" section";
        if !self.check_sequence("schedule", id, false) {
            return None;
        }
        let mut schedules = Vec::new();
        for child in &self.node(id).content {
            let (mut cron, mut timezone) = (None, None);
            for entry in self.mapping(PLACE, *child, false, true) {
                let slot = match entry.id.as_str() {
                    "cron" => &mut cron,
                    "timezone" => &mut timezone,
                    _ => {
                        self.unexpected_key(&entry.key, PLACE, &["cron", "timezone"]);
                        continue;
                    }
                };
                let value = self.string(entry.value, false);
                if !value.value.is_empty() {
                    *slot = Some(value);
                }
            }
            if let Some(cron) = cron {
                schedules.push(ScheduleEntry { cron, timezone });
            }
        }
        Some(Event::Schedule(schedules))
    }

    fn dispatch_input(&mut self, name: Text, id: NodeId) -> DispatchInput {
        let mut input = DispatchInput {
            name,
            description: None,
            required: None,
            default: None,
            kind: InputType::None,
            options: Vec::new(),
        };
        let place = "input settings of workflow_dispatch event";
        for entry in self.mapping(place, id, true, true) {
            match entry.id.as_str() {
                "description" => input.description = Some(self.string(entry.value, true)),
                "required" => input.required = self.flag(entry.value),
                "default" => input.default = Some(self.string(entry.value, true)),
                "type" => {
                    if self.check_string(entry.value, false) {
                        input.kind = self.dispatch_input_type(entry.value).unwrap_or(input.kind);
                    }
                }
                "options" => {
                    input.options = self.string_sequence("options", entry.value, false, false);
                }
                _ => self.unexpected_key(
                    &entry.key,
                    "inputs",
                    &["description", "required", "default"],
                ),
            }
        }
        input
    }

    fn dispatch_input_type(&mut self, id: NodeId) -> Option<InputType> {
        let value = &self.node(id).value;
        Some(match value.as_ref() {
            "string" => InputType::String,
            "number" => InputType::Number,
            "boolean" => InputType::Boolean,
            "choice" => InputType::Choice,
            "environment" => InputType::Environment,
            _ => {
                self.error(
                    id,
                    format!(
                        "input type of workflow_dispatch event must be one of \"string\", \"number\", \"boolean\", \"choice\", \"environment\" but got {}",
                        quote(value)
                    ),
                );
                return None;
            }
        })
    }

    fn dispatch_event(&mut self, pos: Pos, id: NodeId) -> Event {
        let mut inputs = Map::new();
        for entry in self.section("workflow_dispatch", id, true, true) {
            if entry.id != "inputs" {
                self.unexpected_key(&entry.key, "workflow_dispatch", &["inputs"]);
                continue;
            }
            inputs = self
                .section("inputs", entry.value, true, false)
                .into_iter()
                .map(|entry| {
                    let input = self.dispatch_input(entry.key, entry.value);
                    (entry.id, input)
                })
                .collect();
        }
        Event::Dispatch(DispatchEvent { inputs, pos })
    }

    fn repository_dispatch(&mut self, id: NodeId) -> Event {
        let mut types = Vec::new();
        for entry in self.section("repository_dispatch", id, true, true) {
            if entry.id == "types" {
                types = self.string_or_sequence("types", entry.value);
            } else {
                self.unexpected_key(&entry.key, "repository_dispatch", &["types"]);
            }
        }
        Event::RepositoryDispatch(types)
    }

    fn webhook(&mut self, name: Text, id: NodeId) -> Event {
        let section = name.value.clone();
        let mut event = WebhookEvent::new(name);
        for entry in self.section(&section, id, true, true) {
            let slot = match entry.id.as_str() {
                "types" => {
                    event.types = self.string_or_sequence("types", entry.value);
                    continue;
                }
                "workflows" => {
                    event.workflows = self.string_or_sequence("workflows", entry.value);
                    continue;
                }
                "branches" => &mut event.branches,
                "branches-ignore" => &mut event.branches_ignore,
                "tags" => &mut event.tags,
                "tags-ignore" => &mut event.tags_ignore,
                "paths" => &mut event.paths,
                "paths-ignore" => &mut event.paths_ignore,
                _ => {
                    self.unexpected_key(
                        &entry.key,
                        &section,
                        &[
                            "types",
                            "branches",
                            "branches-ignore",
                            "tags",
                            "tags-ignore",
                            "paths",
                            "paths-ignore",
                            "workflows",
                        ],
                    );
                    continue;
                }
            };
            *slot = Some(Filter {
                values: self.string_or_sequence(&entry.key.value, entry.value),
                name: entry.key,
            });
        }
        Event::Webhook(Box::new(event))
    }

    fn call_input(&mut self, name: Text, id: NodeId) -> CallInput {
        let mut input = CallInput {
            name,
            description: None,
            default: None,
            required: false,
            kind: InputType::None,
        };
        let mut typed = false;
        for entry in self.mapping("input of workflow_call event", id, true, true) {
            match entry.id.as_str() {
                "description" => input.description = Some(self.string(entry.value, true)),
                "required" => input.required = self.flag(entry.value).is_some_and(|f| f.value),
                "default" => input.default = Some(self.string(entry.value, true)),
                "type" => {
                    typed = true;
                    if self.check_string(entry.value, false) {
                        input.kind = self.call_input_type(entry.value).unwrap_or(input.kind);
                    }
                }
                _ => self.unexpected_key(
                    &entry.key,
                    "inputs at workflow_call event",
                    &["description", "required", "default", "type"],
                ),
            }
        }
        if !typed {
            self.reports.add(
                input.name.pos,
                format!(
                    "\"type\" is missing at {} input of workflow_call event",
                    quote(&input.name.value)
                ),
            );
        }
        input
    }

    fn call_input_type(&mut self, id: NodeId) -> Option<InputType> {
        let value = &self.node(id).value;
        Some(match value.as_ref() {
            "boolean" => InputType::Boolean,
            "number" => InputType::Number,
            "string" => InputType::String,
            _ => {
                self.error(
                    id,
                    format!(
                        "invalid value {} for input type of workflow_call event. it must be one of \"boolean\", \"number\", or \"string\"",
                        quote(value)
                    ),
                );
                return None;
            }
        })
    }

    fn call_secret(&mut self, name: Text, id: NodeId) -> CallSecret {
        let mut secret = CallSecret {
            name,
            description: None,
            required: false,
        };
        for entry in self.mapping("secret of workflow_call event", id, true, true) {
            match entry.id.as_str() {
                "description" => secret.description = Some(self.string(entry.value, true)),
                "required" => secret.required = self.flag(entry.value).is_some_and(|f| f.value),
                _ => self.unexpected_key(&entry.key, "secrets", &["description", "required"]),
            }
        }
        secret
    }

    fn call_output(&mut self, name: Text, id: NodeId) -> CallOutput {
        let mut output = CallOutput {
            name,
            description: None,
            value: None,
        };
        for entry in self.mapping("output of workflow_call event", id, true, true) {
            match entry.id.as_str() {
                "description" => output.description = Some(self.string(entry.value, true)),
                "value" => output.value = Some(self.string(entry.value, false)),
                _ => self.unexpected_key(
                    &entry.key,
                    "outputs at workflow_call event",
                    &["description", "value"],
                ),
            }
        }
        if output.value.is_none() {
            self.reports.add(
                output.name.pos,
                format!(
                    "\"value\" is missing at {} output of workflow_call event",
                    quote(&output.name.value)
                ),
            );
        }
        output
    }

    fn call_event(&mut self, id: NodeId) -> Event {
        let mut event = CallEvent::default();
        for entry in self.section("workflow_call", id, true, true) {
            match entry.id.as_str() {
                "inputs" => {
                    event.inputs = self
                        .section("inputs", entry.value, true, false)
                        .into_iter()
                        .map(|e| (e.id, self.call_input(e.key, e.value)))
                        .collect();
                }
                "secrets" => {
                    event.secrets = Some(
                        self.section("secrets", entry.value, true, false)
                            .into_iter()
                            .map(|e| (e.id, self.call_secret(e.key, e.value)))
                            .collect(),
                    );
                }
                "outputs" => {
                    event.outputs = self
                        .section("outputs", entry.value, true, false)
                        .into_iter()
                        .map(|e| (e.id, self.call_output(e.key, e.value)))
                        .collect();
                }
                _ => self.unexpected_key(
                    &entry.key,
                    "workflow_call",
                    &["inputs", "secrets", "outputs"],
                ),
            }
        }
        Event::Call(event)
    }

    fn image_version(&mut self, id: NodeId) -> Event {
        let mut event = ImageVersionEvent::default();
        for entry in self.section("image_version", id, true, true) {
            match entry.id.as_str() {
                "names" => event.names = self.string_sequence("names", entry.value, false, false),
                "versions" => {
                    event.versions = self.string_sequence("versions", entry.value, false, false);
                }
                _ => self.unexpected_key(&entry.key, "image_version", &["names", "versions"]),
            }
        }
        Event::ImageVersion(event)
    }

    fn bare_event(&mut self, id: NodeId) -> Option<Event> {
        let name = self.string(id, false);
        match &*name.value {
            "" => None,
            "schedule" => {
                self.error(id, "schedule event must be configured with mapping");
                None
            }
            "repository_dispatch" => Some(Event::RepositoryDispatch(Vec::new())),
            "workflow_dispatch" => Some(Event::Dispatch(DispatchEvent {
                inputs: Map::new(),
                pos: name.pos,
            })),
            "workflow_call" => Some(Event::Call(CallEvent::default())),
            "image_version" => Some(Event::ImageVersion(ImageVersionEvent::default())),
            _ => Some(Event::Webhook(Box::new(WebhookEvent::new(name)))),
        }
    }

    fn events(&mut self, id: NodeId) -> Option<Vec<Event>> {
        let node = self.node(id);
        match node.kind {
            Kind::Scalar => Some(self.bare_event(id).into_iter().collect()),
            Kind::Mapping => Some(
                self.section("on", id, false, true)
                    .into_iter()
                    .filter_map(|entry| match entry.id.as_str() {
                        "schedule" => self.schedule(entry.value),
                        "workflow_dispatch" => {
                            Some(self.dispatch_event(entry.key.pos, entry.value))
                        }
                        "repository_dispatch" => Some(self.repository_dispatch(entry.value)),
                        "workflow_call" => Some(self.call_event(entry.value)),
                        "image_version" => Some(self.image_version(entry.value)),
                        _ => Some(self.webhook(entry.key, entry.value)),
                    })
                    .collect(),
            ),
            Kind::Sequence => {
                _ = self.check_not_empty("on", node.content.len(), id);
                Some(
                    node.content
                        .iter()
                        .filter_map(|child| self.bare_event(*child))
                        .collect(),
                )
            }
            Kind::Document | Kind::Alias(_) => {
                self.error(
                    id,
                    format!(
                        "\"on\" section value is expected to be mapping or sequence but found {} node",
                        node.kind.name()
                    ),
                );
                None
            }
        }
    }

    fn permissions(&mut self, id: NodeId) -> Permissions {
        if self.node(id).is_scalar() {
            return Permissions::All(self.string(id, false));
        }
        Permissions::Scopes(
            self.section("permissions", id, true, false)
                .into_iter()
                .map(|entry| {
                    let value = self.string(entry.value, false);
                    (
                        entry.id,
                        Named {
                            name: entry.key,
                            value,
                        },
                    )
                })
                .collect(),
        )
    }

    fn env(&mut self, id: NodeId) -> Env {
        if self.node(id).is_scalar() {
            Env::Expression(self.expression(id, "mapping value for \"env\" section"))
        } else {
            Env::Vars(self.named("env", id, false))
        }
    }

    fn defaults(&mut self, id: NodeId) -> Option<DefaultsRun> {
        let mut run = None;
        for entry in self.section("defaults", id, false, true) {
            if entry.id != "run" {
                self.unexpected_key(&entry.key, "defaults", &["run"]);
                continue;
            }
            let mut defaults = DefaultsRun::default();
            for entry in self.section("run", entry.value, false, true) {
                match entry.id.as_str() {
                    "shell" => defaults.shell = Some(self.string(entry.value, false)),
                    "working-directory" => {
                        defaults.working_directory = Some(self.string(entry.value, false));
                    }
                    _ => {
                        self.unexpected_key(&entry.key, "run", &["shell", "working-directory"]);
                    }
                }
            }
            run = Some(defaults);
        }
        if run.is_none() {
            self.error(id, "\"defaults\" section should have \"run\" section");
        }
        run
    }

    fn concurrency(&mut self, pos: Pos, id: NodeId) -> Concurrency {
        let mut concurrency = Concurrency::default();
        if self.node(id).is_scalar() {
            concurrency.group = Some(self.string(id, false));
            return concurrency;
        }
        for entry in self.section("concurrency", id, false, true) {
            match entry.id.as_str() {
                "group" => concurrency.group = Some(self.string(entry.value, false)),
                "cancel-in-progress" => concurrency.cancel_in_progress = self.flag(entry.value),
                _ => {
                    self.unexpected_key(
                        &entry.key,
                        "concurrency",
                        &["group", "cancel-in-progress"],
                    );
                }
            }
        }
        if concurrency.group.is_none() {
            self.reports
                .add(pos, "group name is missing in \"concurrency\" section");
        }
        concurrency
    }

    fn environment(&mut self, pos: Pos, id: NodeId) -> Environment {
        let mut environment = Environment::default();
        if self.node(id).is_scalar() {
            environment.name = Some(self.string(id, false));
            return environment;
        }
        for entry in self.section("environment", id, false, true) {
            match entry.id.as_str() {
                "name" => environment.name = Some(self.string(entry.value, false)),
                "url" => environment.url = Some(self.string(entry.value, false)),
                "deployment" => environment.deployment = self.flag(entry.value),
                _ => self.unexpected_key(&entry.key, "environment", &["deployment", "name", "url"]),
            }
        }
        if environment.name.is_none() {
            self.reports
                .add(pos, "name is missing in \"environment\" section");
        }
        environment
    }

    fn outputs(&mut self, id: NodeId) -> Map<Named> {
        let outputs = self.named("outputs", id, false);
        _ = self.check_not_empty("outputs", outputs.len(), id);
        outputs
    }

    fn raw(&mut self, id: NodeId) -> Option<Rc<Raw>> {
        if self.node(id).anchor.is_none() {
            return self.fresh_raw(id);
        }
        if let Some(known) = self.shared.get(&id) {
            return known.clone();
        }
        let raw = self.fresh_raw(id);
        _ = self.shared.insert(id, raw.clone());
        raw
    }

    fn fresh_raw(&mut self, id: NodeId) -> Option<Rc<Raw>> {
        let node = self.node(id);
        let kind = match node.kind {
            Kind::Scalar => RawKind::Scalar(Arc::clone(&node.value)),
            Kind::Sequence => {
                if !self.visit(id) {
                    return None;
                }
                RawKind::Array(
                    node.content
                        .iter()
                        .filter_map(|child| self.raw(*child))
                        .collect(),
                )
            }
            Kind::Mapping => RawKind::Object(
                self.mapping("matrix row value", id, true, false)
                    .into_iter()
                    .filter_map(|entry| Some((entry.id, self.raw(entry.value)?)))
                    .collect(),
            ),
            Kind::Document | Kind::Alias(_) => {
                self.error(
                    id,
                    format!(
                        "unexpected {} node on parsing value in matrix row",
                        node.kind.name()
                    ),
                );
                return None;
            }
        };
        let raw = Raw::new(kind, node.pos);
        if raw.weight > WEIGHT_LIMIT + self.document.len() {
            self.budget.exhaust();
            return None;
        }
        Some(Rc::new(raw))
    }

    fn matrix_combinations(&mut self, section: &str, id: NodeId) -> Option<MatrixCombinations> {
        let node = self.node(id);
        if node.is_scalar() {
            return Some(MatrixCombinations {
                expression: self.expression(id, "array of matrix combination"),
                combinations: Vec::new(),
            });
        }
        if !self.check_sequence(section, id, false) || !self.visit(id) {
            return None;
        }
        let mut combinations = Vec::new();
        for child in &node.content {
            if self.node(*child).is_scalar() {
                combinations.extend(
                    self.expression(*child, "mapping of matrix combination")
                        .map(MatrixCombination::Expression),
                );
                continue;
            }
            let place = format!("element in {} section", quote(section));
            let assigns = self
                .mapping(&place, *child, false, false)
                .into_iter()
                .filter_map(|entry| {
                    let value = self.raw(entry.value)?;
                    Some((
                        entry.id,
                        MatrixAssign {
                            key: entry.key,
                            value,
                        },
                    ))
                })
                .collect();
            combinations.push(MatrixCombination::Assigns(assigns));
        }
        Some(MatrixCombinations {
            combinations,
            expression: None,
        })
    }

    fn matrix_row(&mut self, name: Text, id: NodeId) -> Option<MatrixRow> {
        let node = self.node(id);
        if node.is_scalar() {
            return Some(MatrixRow {
                name: None,
                list: None,
                expression: self.expression(id, "array value for matrix variations"),
            });
        }
        if !self.check_sequence("matrix values", id, false) {
            return None;
        }
        Some(MatrixRow {
            name: Some(name),
            list: self.raw(id),
            expression: None,
        })
    }

    fn matrix(&mut self, pos: Pos, id: NodeId) -> Matrix {
        let node = self.node(id);
        let mut matrix = Matrix {
            rows: Map::new(),
            include: None,
            exclude: None,
            expression: None,
            pos,
        };
        if node.is_scalar() {
            matrix.expression = self.expression(id, "matrix");
            matrix.pos = node.pos;
            return matrix;
        }
        for entry in self.section("matrix", id, false, false) {
            match entry.id.as_str() {
                "include" => matrix.include = self.matrix_combinations("include", entry.value),
                "exclude" => matrix.exclude = self.matrix_combinations("exclude", entry.value),
                _ => {
                    if let Some(row) = self.matrix_row(entry.key, entry.value) {
                        _ = matrix.rows.insert(entry.id, row);
                    }
                }
            }
        }
        matrix
    }

    fn strategy(&mut self, id: NodeId) -> Strategy {
        let mut strategy = Strategy::default();
        for entry in self.section("strategy", id, false, true) {
            match entry.id.as_str() {
                "matrix" => strategy.matrix = Some(self.matrix(entry.key.pos, entry.value)),
                "fail-fast" => strategy.fail_fast = self.flag(entry.value),
                "max-parallel" => {
                    strategy.max_parallel = self.integer(entry.value);
                    self.check_positive(
                        strategy.max_parallel.as_ref(),
                        "max-parallel",
                        entry.value,
                    );
                }
                _ => self.unexpected_key(
                    &entry.key,
                    "strategy",
                    &["matrix", "fail-fast", "max-parallel"],
                ),
            }
        }
        strategy
    }

    fn check_positive(&mut self, number: Option<&Number>, key: &str, id: NodeId) {
        if let Some(number) = number
            && number.expression.is_none()
            && number.value <= 0.0
        {
            self.error(
                id,
                format!(
                    "value at \"{key}\" must be greater than zero: {}",
                    number.value
                ),
            );
        }
    }

    fn credentials(&mut self, pos: Pos, id: NodeId) -> Option<Credentials> {
        let mut credentials = Credentials {
            expression: self.maybe_expression(id),
            ..Credentials::default()
        };
        if credentials.expression.is_some() {
            return Some(credentials);
        }
        for entry in self.section("credentials", id, false, true) {
            match entry.id.as_str() {
                "username" => credentials.username = Some(self.string(entry.value, false)),
                "password" => credentials.password = Some(self.string(entry.value, false)),
                _ => self.unexpected_key(&entry.key, "credentials", &["username", "password"]),
            }
        }
        if credentials.username.is_none() || credentials.password.is_none() {
            self.reports.add(
                pos,
                "both \"username\" and \"password\" must be specified in \"credentials\" section",
            );
            return None;
        }
        Some(credentials)
    }

    fn container(&mut self, section: &str, pos: Pos, id: NodeId) -> Container {
        let mut container = Container::default();
        if self.node(id).is_scalar() {
            container.image = Some(self.string(id, false));
            return container;
        }
        for entry in self.section(section, id, false, true) {
            match entry.id.as_str() {
                "image" => container.image = Some(self.string(entry.value, false)),
                "credentials" => {
                    container.credentials = self.credentials(entry.key.pos, entry.value);
                }
                "env" => container.env = Some(self.env(entry.value)),
                "ports" => {
                    container.ports = self.string_sequence("ports", entry.value, true, false);
                }
                "volumes" => {
                    container.ports = self.string_sequence("volumes", entry.value, true, false);
                }
                "options" => container.options = Some(self.string(entry.value, true)),
                _ => self.unexpected_key(
                    &entry.key,
                    section,
                    &["image", "credentials", "env", "ports", "volumes", "options"],
                ),
            }
        }
        if container.image.is_none() {
            self.reports.add(
                pos,
                format!("\"image\" is missing in {} section", quote(section)),
            );
        }
        container
    }

    fn services(&mut self, id: NodeId) -> Services {
        if let Some(expression) = self.maybe_expression(id) {
            return Services::Expression(expression);
        }
        Services::Items(
            self.section("services", id, false, false)
                .into_iter()
                .map(|entry| {
                    let container = self.container("services", entry.key.pos, entry.value);
                    (
                        entry.id,
                        Service {
                            name: entry.key,
                            container,
                        },
                    )
                })
                .collect(),
        )
    }

    fn timeout_minutes(&mut self, id: NodeId) -> Option<Number> {
        let number = self.float(id);
        self.check_positive(number.as_ref(), "timeout-minutes", id);
        number
    }

    fn exec_action(&mut self, entries: Vec<Entry>, docker: bool) -> Exec {
        let mut action = ExecAction::default();
        for entry in entries {
            match entry.id.as_str() {
                "uses" => action.uses = Some(self.string(entry.value, false)),
                "with" => {
                    for input in self.section("with", entry.value, false, false) {
                        match input.id.as_str() {
                            "entrypoint" if docker => {
                                action.entrypoint = Some(self.string(input.value, false));
                            }
                            "args" if docker => {
                                action.args = Some(self.string(input.value, true));
                            }
                            _ => {
                                let value = self.string(input.value, true);
                                _ = action.inputs.insert(
                                    input.id,
                                    Named {
                                        name: input.key,
                                        value,
                                    },
                                );
                            }
                        }
                    }
                }
                id if COMMON_STEP_KEYS.contains(&id) => {}
                _ => {
                    let expected = [&COMMON_STEP_KEYS[..], &["uses", "with"]].concat();
                    self.unexpected_key(&entry.key, "step to execute action", &expected);
                }
            }
        }
        Exec::Action(action)
    }

    fn exec_run(&mut self, entries: Vec<Entry>) -> Exec {
        let mut run = ExecRun {
            run: None,
            shell: None,
            working_directory: None,
            run_pos: Pos { line: 0, col: 0 },
        };
        for entry in entries {
            match entry.id.as_str() {
                "run" => {
                    run.run = Some(self.string(entry.value, false));
                    run.run_pos = entry.key.pos;
                }
                "shell" => run.shell = Some(self.string(entry.value, false)),
                "working-directory" => {
                    run.working_directory = Some(self.string(entry.value, false));
                }
                id if COMMON_STEP_KEYS.contains(&id) => {}
                _ => {
                    let expected = [
                        &COMMON_STEP_KEYS[..],
                        &["run", "shell", "working-directory"],
                    ]
                    .concat();
                    self.unexpected_key(&entry.key, "step to run shell command", &expected);
                }
            }
        }
        Exec::Run(run)
    }

    fn step(&mut self, id: NodeId) -> Step {
        enum Which {
            Action,
            Docker,
            Run,
        }
        let mut step = Step {
            id: None,
            condition: None,
            name: None,
            exec: None,
            env: None,
            continue_on_error: None,
            timeout_minutes: None,
        };
        let mut which = None;
        let entries = self.mapping("element of \"steps\" section", id, false, true);
        for entry in &entries {
            let value = entry.value;
            match entry.id.as_str() {
                "id" => step.id = Some(self.string(value, false)),
                "if" => step.condition = Some(self.string(value, false)),
                "name" => step.name = Some(self.string(value, true)),
                "env" => step.env = Some(self.env(value)),
                "continue-on-error" => step.continue_on_error = self.flag(value),
                "timeout-minutes" => step.timeout_minutes = self.timeout_minutes(value),
                "uses" => {
                    which = Some(if self.node(value).value.starts_with("docker://") {
                        Which::Docker
                    } else {
                        Which::Action
                    });
                }
                "run" => which = Some(Which::Run),
                _ => {}
            }
        }
        step.exec = match which {
            Some(Which::Action) => Some(self.exec_action(entries, false)),
            Some(Which::Docker) => Some(self.exec_action(entries, true)),
            Some(Which::Run) => Some(self.exec_run(entries)),
            None => {
                self.error(
                    id,
                    "step must run script with \"run\" section or run action with \"uses\" section",
                );
                None
            }
        };
        step
    }

    fn steps(&mut self, id: NodeId) -> Option<Vec<Step>> {
        if !self.check_sequence("steps", id, false) || !self.visit(id) {
            return None;
        }
        Some(
            self.node(id)
                .content
                .iter()
                .map(|child| self.step(*child))
                .collect(),
        )
    }

    fn runs_on(&mut self, id: NodeId) -> Runner {
        let mut runner = Runner {
            labels_expression: self.maybe_expression(id),
            ..Runner::default()
        };
        if runner.labels_expression.is_some() {
            return runner;
        }
        if matches!(self.node(id).kind, Kind::Scalar | Kind::Sequence) {
            runner.labels = self.string_or_sequence("runs-on", id);
            return runner;
        }
        for entry in self.section("runs-on", id, false, true) {
            match entry.id.as_str() {
                "labels" => {
                    if let Some(expression) = self.maybe_expression(entry.value) {
                        runner.labels_expression = Some(expression);
                    } else {
                        runner.labels = self.string_or_sequence("labels", entry.value);
                    }
                }
                "group" => runner.group = Some(self.string(entry.value, false)),
                _ => self.unexpected_key(&entry.key, "runs-on", &["labels", "group"]),
            }
        }
        runner
    }

    fn snapshot(&mut self, pos: Pos, id: NodeId) -> Option<Snapshot> {
        let mut snapshot = Snapshot::default();
        match self.node(id).kind {
            Kind::Scalar => snapshot.image_name = Some(self.string(id, false)),
            Kind::Mapping => {
                for entry in self.section("on", id, false, true) {
                    let slot = match entry.id.as_str() {
                        "image-name" => &mut snapshot.image_name,
                        "version" => &mut snapshot.version,
                        "if" => &mut snapshot.condition,
                        _ => {
                            self.unexpected_key(
                                &entry.key,
                                "snapshot",
                                &["image-name", "version", "if"],
                            );
                            continue;
                        }
                    };
                    *slot = Some(self.string(entry.value, false));
                }
                if snapshot.image_name.is_none() {
                    self.reports.add(
                        pos,
                        "\"snapshot\" section must have \"image-name\" configuration",
                    );
                }
            }
            kind => {
                self.error(
                    id,
                    format!(
                        "\"snapshot\" section value must be string or mapping but found {} node",
                        kind.name()
                    ),
                );
                return None;
            }
        }
        Some(snapshot)
    }

    fn call_secrets(&mut self, call: &mut WorkflowCall, id: NodeId) {
        let node = self.node(id);
        if !node.is_scalar() {
            call.secrets = self.named("secrets", id, false);
        } else if &*node.value == "inherit" {
            call.inherit_secrets = true;
        } else {
            self.error(
                id,
                format!(
                    "expected mapping node for secrets or \"inherit\" string node but found {} node",
                    quote(&node.value)
                ),
            );
        }
    }

    fn needs(&mut self, id: NodeId) -> Vec<Text> {
        if self.node(id).is_scalar() {
            vec![self.string(id, false)]
        } else {
            self.string_sequence("needs", id, false, false)
        }
    }

    fn job(&mut self, id: Text, node: NodeId) -> Job {
        let mut call = WorkflowCall::default();
        let mut steps_only: Option<Text> = None;
        let mut call_only: Option<Text> = None;
        let place = format!("{} job", quote(&id.value));
        let mut job = Job::new(id);
        for entry in self.mapping(&place, node, false, true) {
            let (key, value) = (entry.key, entry.value);
            match entry.id.as_str() {
                "name" => job.name = Some(self.string(value, true)),
                "needs" => job.needs = self.needs(value),
                "permissions" => job.permissions = Some(self.permissions(value)),
                "concurrency" => job.concurrency = Some(self.concurrency(key.pos, value)),
                "if" => job.condition = Some(self.string(value, false)),
                "strategy" => job.strategy = Some(self.strategy(value)),
                "services" => job.services = Some(self.services(value)),
                "snapshot" => job.snapshot = self.snapshot(key.pos, value),
                "uses" | "with" | "secrets" => {
                    match entry.id.as_str() {
                        "uses" => call.uses = Some(self.string(value, false)),
                        "with" => call.inputs = self.named("with", value, false),
                        _ => self.call_secrets(&mut call, value),
                    }
                    call_only = Some(key);
                }
                name => {
                    if self.steps_only_key(&mut job, name, key.pos, value) {
                        steps_only = Some(key);
                    } else {
                        self.unexpected_job_key(&key);
                    }
                }
            }
        }
        self.finish_job(&mut job, call, steps_only.as_ref(), call_only.as_ref());
        job
    }

    fn steps_only_key(&mut self, job: &mut Job, name: &str, pos: Pos, value: NodeId) -> bool {
        match name {
            "runs-on" => job.runs_on = Some(self.runs_on(value)),
            "environment" => job.environment = Some(self.environment(pos, value)),
            "outputs" => job.outputs = self.outputs(value),
            "env" => job.env = Some(self.env(value)),
            "defaults" => job.defaults = self.defaults(value),
            "steps" => job.steps = self.steps(value),
            "timeout-minutes" => job.timeout_minutes = self.timeout_minutes(value),
            "continue-on-error" => job.continue_on_error = self.flag(value),
            "container" => job.container = Some(self.container("container", pos, value)),
            _ => return false,
        }
        true
    }

    fn unexpected_job_key(&mut self, key: &Text) {
        self.unexpected_key(
            key,
            "job",
            &[
                "name",
                "needs",
                "runs-on",
                "permissions",
                "environment",
                "concurrency",
                "outputs",
                "env",
                "defaults",
                "if",
                "steps",
                "timeout-minutes",
                "strategy",
                "continue-on-error",
                "container",
                "services",
                "uses",
                "with",
                "secrets",
                "snapshot",
            ],
        );
    }

    fn finish_job(
        &mut self,
        job: &mut Job,
        call: WorkflowCall,
        steps_only: Option<&Text>,
        call_only: Option<&Text>,
    ) {
        let name = quote(&job.id.value);
        if call.uses.is_some() {
            if let Some(key) = steps_only {
                self.reports.add(
                    key.pos,
                    format!(
                        "when a reusable workflow is called with \"uses\", {} is not available. only following keys are allowed: \"name\", \"uses\", \"with\", \"secrets\", \"needs\", \"if\", and \"permissions\" in job {name}",
                        quote(&key.value)
                    ),
                );
            } else {
                job.call = Some(call);
            }
            return;
        }
        if job.steps.is_none() {
            self.reports.add(
                job.id.pos,
                format!("\"steps\" section is missing in job {name}"),
            );
        }
        if job.runs_on.is_none() {
            self.reports.add(
                job.id.pos,
                format!("\"runs-on\" section is missing in job {name}"),
            );
        }
        if let Some(key) = call_only {
            self.reports.add(
                key.pos,
                format!(
                    "{} is only available for a reusable workflow call with \"uses\" but \"uses\" is not found in job {name}",
                    quote(&key.value)
                ),
            );
        }
    }

    fn jobs(&mut self, id: NodeId) -> Map<Job> {
        self.section("jobs", id, false, false)
            .into_iter()
            .map(|entry| (entry.id, self.job(entry.key, entry.value)))
            .collect()
    }

    fn workflow(&mut self) -> Workflow {
        let root = self.document.root;
        let mut workflow = Workflow::default();
        let Some(body) = self.node(root).content.first().copied() else {
            self.error(root, "workflow is empty");
            return workflow;
        };
        for entry in self.section("workflow", body, false, true) {
            let (key, value) = (entry.key, entry.value);
            match entry.id.as_str() {
                "name" => workflow.name = Some(self.string(value, true)),
                "on" => workflow.on = self.events(value),
                "permissions" => workflow.permissions = Some(self.permissions(value)),
                "env" => workflow.env = Some(self.env(value)),
                "defaults" => workflow.defaults = self.defaults(value),
                "concurrency" => workflow.concurrency = Some(self.concurrency(key.pos, value)),
                "jobs" => workflow.jobs = Some(self.jobs(value)),
                "run-name" => workflow.run_name = Some(self.string(value, false)),
                _ => self.unexpected_key(
                    &key,
                    "workflow",
                    &[
                        "name",
                        "run-name",
                        "on",
                        "permissions",
                        "env",
                        "defaults",
                        "concurrency",
                        "jobs",
                    ],
                ),
            }
        }
        if workflow.on.is_none() {
            self.error(root, "\"on\" section is missing in workflow");
        }
        if workflow.jobs.is_none() {
            self.error(root, "\"jobs\" section is missing in workflow");
        }
        workflow
    }
}
