use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Finding;
use super::annotation::Annotations;
use super::config::Config;
use super::eval::{Evaluator, Scope, UNKNOWN, constant};
use super::expression::{references, start};
use super::rules::is_constraint;
use super::source::{File, Source, read};
use super::types;
use super::value::{Type, Value, convert, type_of};
use crate::hcl::ast::{Attribute, Block, Expr, ExprKind, Item, Part};
use crate::hcl::{lexer, parser};
use crate::limit;
use crate::text::Span;

const MAX_CALLS: usize = 10;
const MAX_INSTANCES: u32 = 100;
const MAX_CHILDREN: usize = 8;

#[derive(Debug, Clone)]
pub(super) struct Unit<'m, 'a> {
    pub(super) file: usize,
    pub(super) block: &'m Block<'a>,
    pub(super) attributes: Vec<(usize, &'m Attribute<'a>)>,
    pub(super) blocks: Vec<(usize, &'m Block<'a>)>,
}

impl<'m, 'a> Unit<'m, 'a> {
    fn new(file: usize, block: &'m Block<'a>) -> Self {
        let mut unit = Self {
            file,
            block,
            attributes: Vec::new(),
            blocks: Vec::new(),
        };
        for item in &block.body.items {
            match item {
                Item::Attribute(attribute) => unit.attributes.push((file, attribute)),
                Item::Block(block) => unit.blocks.push((file, block)),
            }
        }
        unit
    }

    pub(super) fn label(&self, index: usize) -> &'a str {
        self.block.labels.get(index).map_or("", |label| label.text)
    }

    pub(super) fn get(&self, name: &str) -> Option<(usize, &'m Attribute<'a>)> {
        self.attributes
            .iter()
            .find(|(_, attribute)| attribute.name.text == name)
            .copied()
    }

    fn override_with(&mut self, other: &Self) {
        for (file, attribute) in &other.attributes {
            self.attributes
                .retain(|(_, known)| known.name.text != attribute.name.text);
            self.attributes.push((*file, attribute));
        }
        if self.block.name.text == "terraform" {
            self.blocks.extend(&other.blocks);
            return;
        }
        let replaced: HashSet<&str> = other
            .blocks
            .iter()
            .map(|(_, block)| block.name.text)
            .collect();
        self.blocks
            .retain(|(_, known)| !replaced.contains(known.name.text));
        self.blocks.extend(&other.blocks);
    }
}

pub(super) fn attribute_span(attribute: &Attribute<'_>) -> Span {
    attribute.name.span.to(attribute.value.span)
}

pub(super) fn quoted(expr: &Expr<'_>) -> Option<String> {
    match &expr.kind {
        ExprKind::Template(_) => constant(expr).ok()?.text(),
        _ => None,
    }
}

#[derive(Debug)]
pub(super) struct Module<'m, 'a> {
    pub(super) files: &'m [File<'a>],
    units: Vec<Unit<'m, 'a>>,
}

fn alias(unit: &Unit<'_, '_>) -> Option<String> {
    quoted(&unit.get("alias")?.1.value)
}

impl<'m, 'a> Module<'m, 'a> {
    pub(super) fn new(files: &'m [File<'a>]) -> Self {
        let mut units: Vec<Unit<'m, 'a>> = Vec::new();
        for (index, file) in files.iter().enumerate() {
            for item in &file.tree.body.items {
                let Item::Block(block) = item else {
                    continue;
                };
                let unit = Unit::new(index, block);
                if !file.source.is_override() || block.name.text == "locals" {
                    units.push(unit);
                } else if let Some(known) = overridden(&unit, &mut units) {
                    known.override_with(&unit);
                }
            }
        }
        Self { files, units }
    }

    pub(super) fn all(&self, kind: &str) -> impl Iterator<Item = &Unit<'m, 'a>> {
        self.units
            .iter()
            .filter(move |unit| unit.block.name.text == kind)
    }

    pub(super) fn units(&self) -> &[Unit<'m, 'a>] {
        &self.units
    }

    pub(super) fn span(&self, file: usize, block: &Block<'_>) -> Span {
        if self.is_json(file) {
            return block.open;
        }
        block
            .labels
            .last()
            .map_or(block.name.span, |label| block.name.span.to(label.span))
    }

    pub(super) fn error(&self, file: usize, span: Span, message: impl Into<String>) -> Finding {
        self.files.get(file).map_or_else(
            || super::nowhere(String::new()),
            |file| file.source.error(span, message),
        )
    }

    pub(super) fn values(&self) -> impl Iterator<Item = (usize, &'m Expr<'a>)> + '_ {
        self.files
            .iter()
            .enumerate()
            .flat_map(|(index, file)| file.values().into_iter().map(move |value| (index, value)))
    }

    pub(super) fn scope(
        &self,
        given: &HashMap<String, Value>,
        base: PathBuf,
        path: String,
    ) -> Scope<'m, 'a> {
        let mut scope = Scope {
            base,
            module: path,
            ..Scope::default()
        };
        for unit in self.all("variable") {
            let name = unit.label(0);
            let given = given.get(name);
            let value = self.variable(unit, given);
            _ = scope.variables.insert(name.to_owned(), value);
            if given.is_some_and(|given| convert(given, &self.type_of(unit)).is_err()) {
                let place = (unit.file, self.span(unit.file, unit.block));
                _ = scope.wrong.insert(name.to_owned(), place);
            }
        }
        for unit in self.all("locals") {
            for (file, attribute) in &unit.attributes {
                _ = scope
                    .locals
                    .insert(attribute.name.text, (*file, &attribute.value));
            }
        }
        scope.calls = self
            .all("module")
            .flat_map(|unit| &unit.attributes)
            .copied()
            .collect();
        scope
    }

    fn variable(&self, unit: &Unit<'m, 'a>, given: Option<&Value>) -> Value {
        let hidden = ["sensitive", "ephemeral"].iter().any(|name| {
            unit.get(name)
                .and_then(|(_, attribute)| constant(&attribute.value).ok()?.bool())
                .unwrap_or(false)
        });
        let kind = self.type_of(unit);
        let given = given.filter(|value| {
            **value != Value::Null
                || Self::evaluate(unit, "nullable", &Scope::default())
                    .bool()
                    .unwrap_or(true)
        });
        let value = given
            .cloned()
            .or_else(|| constant(&unit.get("default")?.1.value).ok());
        let value = value
            .and_then(|value| convert(&value, &kind).ok())
            .unwrap_or(Value::Unknown(kind));
        if hidden {
            Value::Unknown(type_of(&value))
        } else {
            value
        }
    }

    fn type_of(&self, unit: &Unit<'m, 'a>) -> Type {
        unit.get("type")
            .and_then(|(file, attribute)| self.kind(file, &attribute.value).ok())
            .unwrap_or(Type::Any)
    }

    fn input(&self, text: &str) -> Result<(String, Value), String> {
        let (name, value) = text
            .split_once('=')
            .ok_or_else(|| format!("`{text}` in `variables` needs a name, `=` and a value"))?;
        let unit = self
            .all("variable")
            .find(|unit| unit.label(0) == name)
            .ok_or_else(|| format!("the variable `{name}` is not declared"))?;
        let value = match self.type_of(unit) {
            Type::Any | Type::Bool | Type::Number | Type::Text => Value::Text(value.to_owned()),
            _ => lexer::lex(value)
                .and_then(|tokens| {
                    parser::parse_expression(value, &tokens).map(|expr| constant(&expr))
                })
                .ok()
                .and_then(Result::ok)
                .ok_or_else(|| format!("wrong value for the variable `{name}`"))?,
        };
        Ok((name.to_owned(), value))
    }

    fn kind(&self, file: usize, value: &Expr<'a>) -> Result<Type, types::Problems> {
        if !self.is_json(file) {
            return types::decode(value);
        }
        let ExprKind::Template(template) = &value.kind else {
            return types::decode(value);
        };
        let [Part::Literal(name)] = &template.parts[..] else {
            return types::decode(value);
        };
        let parsed = lexer::lex(name.text)
            .and_then(|tokens| parser::parse_expression(name.text, &tokens))
            .map_err(|error| vec![(value.span, error.message)])?;
        types::decode(&parsed).map_err(|problems| {
            problems
                .into_iter()
                .map(|(span, message)| {
                    let base = value.span.start;
                    (Span::new(base + span.start, base + span.end), message)
                })
                .collect()
        })
    }

    pub(super) fn check(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for (index, file) in self.files.iter().enumerate() {
            for item in &file.tree.body.items {
                if let Item::Block(block) = item {
                    self.check_block(index, block, &mut findings);
                }
            }
        }
        if findings.is_empty() {
            for unit in self.all("variable") {
                self.check_variable(unit, &mut findings);
            }
        }
        findings
    }

    fn check_block(&self, file: usize, block: &Block<'a>, findings: &mut Vec<Finding>) {
        let wanted = match block.name.text {
            "resource" => 2,
            "module" | "variable" => 1,
            "locals" => 0,
            _ => return,
        };
        if let Some(extra) = block.labels.get(wanted) {
            findings.push(self.error(
                file,
                extra.span,
                format!("a `{}` block takes {wanted} names", block.name.text),
            ));
            return;
        }
        if block.labels.len() < wanted {
            findings.push(self.error(
                file,
                block.open,
                format!("a `{}` block needs {wanted} names", block.name.text),
            ));
            return;
        }
        if block.name.text == "locals" {
            for item in &block.body.items {
                if let Item::Block(inner) = item {
                    findings.push(self.error(
                        file,
                        inner.name.span,
                        "a `locals` block holds only values",
                    ));
                }
            }
        }
    }

    fn check_variable(&self, unit: &Unit<'_, 'a>, findings: &mut Vec<Finding>) {
        let mut kind = Type::Any;
        if let Some((file, attribute)) = unit.get("type") {
            match self.kind(file, &attribute.value) {
                Ok(found) => kind = found,
                Err(problems) => {
                    for (span, message) in problems {
                        findings.push(self.error(file, span, message));
                    }
                }
            }
        }
        if let Some((file, attribute)) = unit.get("default") {
            match constant(&attribute.value) {
                Ok(value) if convert(&value, &kind).is_ok() => {}
                Ok(_) => findings.push(self.error(
                    file,
                    attribute.value.span,
                    "the default value does not have the type of the variable",
                )),
                Err(problems) => {
                    for (span, message) in problems {
                        findings.push(self.error(file, span, message));
                    }
                }
            }
        }
        for name in ["sensitive", "ephemeral", "nullable"] {
            let Some((file, attribute)) = unit.get(name) else {
                continue;
            };
            match constant(&attribute.value) {
                Ok(value) if value.bool().is_some() => {}
                Ok(_) => findings.push(self.error(
                    file,
                    self.place(file, &attribute.value),
                    format!("`{name}` must be `true` or `false`"),
                )),
                Err(problems) => {
                    for (span, message) in problems {
                        let span = if self.is_json(file) {
                            attribute.value.span
                        } else {
                            span
                        };
                        findings.push(self.error(file, span, message));
                    }
                }
            }
        }
    }

    fn place(&self, file: usize, value: &Expr<'a>) -> Span {
        if self.is_json(file) {
            value.span
        } else {
            start(value)
        }
    }

    fn is_json(&self, file: usize) -> bool {
        self.files
            .get(file)
            .is_some_and(|file| file.source.is_json())
    }

    pub(super) fn evaluate(unit: &Unit<'m, 'a>, name: &str, scope: &Scope<'m, 'a>) -> Value {
        unit.get(name).map_or(Value::Null, |(file, attribute)| {
            Evaluator::new(Some(scope))
                .quiet(file, &attribute.value)
                .unwrap_or(UNKNOWN)
        })
    }

    pub(super) fn check_versions(&self, scope: &Scope<'m, 'a>) -> Vec<Finding> {
        let mut findings = Vec::new();
        for unit in self.all("terraform") {
            if let Some((file, attribute)) = unit.get("required_version") {
                let value = constant(&attribute.value).unwrap_or(Value::List(Vec::new()));
                self.check_version(file, attribute, &value, &mut findings);
            }
        }
        for unit in self.all("module") {
            if let Some((file, attribute)) = unit.get("version") {
                let value = Self::evaluate(unit, "version", scope);
                self.check_version(file, attribute, &value, &mut findings);
            }
        }
        findings
    }

    fn check_version(
        &self,
        file: usize,
        attribute: &Attribute<'_>,
        value: &Value,
        findings: &mut Vec<Finding>,
    ) {
        let valid = match value {
            Value::Unknown(_) | Value::Null => true,
            value => value.text().is_some_and(|text| is_constraint(&text)),
        };
        if !valid {
            findings.push(self.error(
                file,
                attribute.value.span,
                "this is not a version constraint, such as `>= 1.2` or `~> 1.2`",
            ));
        }
    }

    pub(super) fn providers(&self) -> Vec<Provider<'a>> {
        let mut found = Vec::new();
        for unit in &self.units {
            let span = self.span(unit.file, unit.block);
            match unit.block.name.text {
                "resource" | "data" | "ephemeral" => {
                    found.push(resource_provider(unit, span));
                }
                "provider" => found.push(Provider {
                    name: unit.label(0).to_owned(),
                    alias: None,
                    file: unit.file,
                    span,
                }),
                "check" => {
                    for (file, block) in &unit.blocks {
                        if block.name.text == "data" {
                            let span = self.span(*file, block);
                            found.push(resource_provider(&Unit::new(*file, block), span));
                        }
                    }
                }
                "module" => found.extend(module_providers(unit, span)),
                _ => {}
            }
        }
        for (file, value) in self.values() {
            super::expression::walk(value, &mut |expr| {
                if let ExprKind::Call(call) = &expr.kind
                    && let Some(rest) = call.name.text.strip_prefix("provider::")
                    && let Some((name, _)) = rest.split_once("::")
                {
                    found.push(Provider {
                        name: name.to_owned(),
                        alias: None,
                        file,
                        span: expr.span,
                    });
                }
            });
        }
        found
    }
}

#[derive(Debug)]
pub(super) struct Provider<'a> {
    pub(super) name: String,
    pub(super) alias: Option<&'a str>,
    pub(super) file: usize,
    pub(super) span: Span,
}

fn provider_address<'a>(value: &Expr<'a>) -> Option<(String, Option<&'a str>)> {
    if let ExprKind::Template(template) = &value.kind {
        let [Part::Literal(name)] = &template.parts[..] else {
            return None;
        };
        let mut parts = name.text.split('.');
        return Some((parts.next()?.to_owned(), parts.next()));
    }
    let found = references(value).into_iter().next()?;
    Some((found.root.to_owned(), found.name(0)))
}

fn resource_provider<'a>(unit: &Unit<'_, 'a>, span: Span) -> Provider<'a> {
    let kind = unit.label(0);
    let implied = kind.split_once('_').map_or(kind, |(name, _)| name);
    let (name, alias) = unit
        .get("provider")
        .and_then(|(_, attribute)| provider_address(&attribute.value))
        .unwrap_or_else(|| (implied.to_owned(), None));
    Provider {
        name,
        alias,
        file: unit.file,
        span,
    }
}

fn module_providers<'a>(unit: &Unit<'_, 'a>, span: Span) -> Vec<Provider<'a>> {
    let Some((_, attribute)) = unit.get("providers") else {
        return Vec::new();
    };
    let ExprKind::Object(items) = &attribute.value.kind else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|(_, value)| provider_address(value))
        .map(|(name, alias)| Provider {
            name,
            alias,
            file: unit.file,
            span,
        })
        .collect()
}

fn overridden<'u, 'm, 'a>(
    unit: &Unit<'m, 'a>,
    units: &'u mut Vec<Unit<'m, 'a>>,
) -> Option<&'u mut Unit<'m, 'a>> {
    let labels = |unit: &Unit<'_, 'a>| -> Vec<&'a str> {
        unit.block.labels.iter().map(|label| label.text).collect()
    };
    let same = |known: &Unit<'m, 'a>| {
        unit.block.name.text == known.block.name.text && labels(unit) == labels(known)
    };
    let mut index = units.iter().position(same)?;
    if unit.block.name.text == "provider"
        && let Some(wanted) = alias(unit)
        && let Some(exact) = units
            .iter()
            .position(|known| same(known) && alias(known).as_ref() == Some(&wanted))
        && exact != index
    {
        _ = units.remove(index);
        index = exact - 1;
    }
    units.get_mut(index)
}

pub(super) fn sources(root: &Path, dir: &Path) -> Result<Vec<Source>, Vec<Finding>> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_terraform(name))
        .collect();
    names.sort();
    load(root, dir, &names)
}

fn is_terraform(name: &str) -> bool {
    let hidden = name.starts_with('.') || name.ends_with('~');
    let backup = name.starts_with('#') && name.ends_with('#');
    let plain = name.strip_suffix(".json").unwrap_or(name);
    !hidden && !backup && plain.strip_suffix(".tf").is_some()
}

fn shown(dir: &Path, name: &str) -> String {
    dir.join(name).display().to_string().replace('\\', "/")
}

fn load(root: &Path, dir: &Path, names: &[String]) -> Result<Vec<Source>, Vec<Finding>> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for name in names {
        match read(&root.join(dir).join(name), shown(dir, name)) {
            Ok(source) => found.push(source),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        found.sort_by_key(Source::is_override);
        Ok(found)
    } else {
        Err(errors)
    }
}

pub(super) fn parse(sources: &[Source]) -> Result<Vec<File<'_>>, Vec<Finding>> {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for source in sources {
        match source.parse() {
            Ok(tree) => files.push(File { source, tree }),
            Err(found) => errors.extend(found),
        }
    }
    if errors.is_empty() {
        Ok(files)
    } else {
        Err(errors)
    }
}

pub(super) fn annotations(files: &[File<'_>]) -> Result<Vec<Annotations>, Vec<Finding>> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for file in files {
        match Annotations::read(file) {
            Ok(annotations) => found.push(annotations),
            Err(problems) => errors.extend(problems),
        }
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(errors)
    }
}

pub(super) fn given(
    root: &Path,
    dir: &Path,
    config: &Config,
    module: &Module<'_, '_>,
) -> Result<HashMap<String, Value>, Vec<Finding>> {
    let mut automatic: Vec<String> = std::fs::read_dir(root.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            let plain = name.strip_suffix(".json").unwrap_or(name);
            plain.strip_suffix(".auto.tfvars").is_some()
        })
        .collect();
    automatic.sort();
    let mut names = Vec::new();
    if root.join(dir).join("terraform.tfvars").is_file() {
        names.push("terraform.tfvars".to_owned());
    }
    names.extend(automatic);
    names.extend(config.varfiles.iter().cloned());
    let sources = load(root, dir, &names)?;
    let mut values = HashMap::new();
    let mut errors = Vec::new();
    for source in &sources {
        match assignments(source) {
            Ok(found) => values.extend(found),
            Err(found) => errors.extend(found),
        }
    }
    for text in &config.variables {
        match module.input(text) {
            Ok((name, value)) => _ = values.insert(name, value),
            Err(message) => errors.push(super::nowhere(message)),
        }
    }
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors)
    }
}

fn assignments(source: &Source) -> Result<Vec<(String, Value)>, Vec<Finding>> {
    let tree = if source.is_json() {
        source.parse_json(|_| None)
    } else {
        source.parse()
    }?;
    let mut values = Vec::new();
    let mut errors = Vec::new();
    for item in &tree.body.items {
        match item {
            Item::Block(block) => {
                errors.push(source.error(block.name.span, "a file of variables holds only values"));
            }
            Item::Attribute(attribute) => match constant(&attribute.value) {
                Ok(value) => values.push((attribute.name.text.to_owned(), value)),
                Err(problems) => errors.extend(
                    problems
                        .into_iter()
                        .map(|(span, message)| source.error(span, message)),
                ),
            },
        }
    }
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors)
    }
}

#[must_use]
pub fn normal(path: &Path) -> PathBuf {
    let mut output = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if output.file_name().is_some() => {
                _ = output.pop();
            }
            other => output.push(other),
        }
    }
    output
}

pub(super) struct Calls<'c> {
    pub(super) root: &'c Path,
    pub(super) follow: bool,
    pub(super) active: Vec<PathBuf>,
}

impl Calls<'_> {
    pub(super) fn check<'m, 'a>(
        &mut self,
        module: &Module<'m, 'a>,
        scope: &Scope<'m, 'a>,
    ) -> Vec<Finding> {
        let mut findings = Vec::new();
        let last: HashMap<&str, &Unit<'m, 'a>> = module
            .all("module")
            .map(|unit| (unit.label(0), unit))
            .collect();
        let mut units: Vec<_> = module.all("module").collect();
        units.sort_by_key(|unit| unit.label(0));
        for unit in units {
            if let Some(target) = last.get(unit.label(0))
                && !self.call(module, unit, target, scope, &mut findings)
            {
                break;
            }
        }
        findings
    }

    fn call<'m, 'a>(
        &mut self,
        module: &Module<'m, 'a>,
        unit: &Unit<'m, 'a>,
        target: &Unit<'m, 'a>,
        scope: &Scope<'m, 'a>,
        findings: &mut Vec<Finding>,
    ) -> bool {
        let Some((file, attribute)) = target.get("source") else {
            findings.push(module.error(
                target.file,
                module.span(target.file, target.block),
                "this module has no `source`",
            ));
            return true;
        };
        let mut evaluator = Evaluator::new(Some(scope));
        let source = evaluator.eval_in(file, &attribute.value);
        let Some(source) = source else {
            report(module, evaluator, findings);
            return true;
        };
        let Some(source) = source.text() else {
            if !matches!(source, Value::Unknown(_)) {
                findings.push(module.error(
                    file,
                    attribute.value.span,
                    "the `source` of a module must be a string",
                ));
            }
            return true;
        };
        let local = source.starts_with("./") || source.starts_with("../");
        if !local || !self.follow {
            return true;
        }
        let Some(dir) = self.active.last().map(|dir| normal(&dir.join(&source))) else {
            return true;
        };
        let deep = self.active.len() > MAX_CALLS;
        if deep || !self.root.join(&dir).is_dir() {
            findings.push(module.error(
                target.file,
                module.span(target.file, target.block),
                format!("the module directory `{source}` cannot be used"),
            ));
            return !deep;
        }
        let path = format!("{}/{source}", scope.module);
        if let Err(found) = self.child((dir, path), module, unit, scope, findings) {
            findings.extend(found);
        }
        true
    }

    fn child<'m, 'a>(
        &mut self,
        (dir, path): (PathBuf, String),
        parent: &Module<'m, 'a>,
        unit: &Unit<'m, 'a>,
        scope: &Scope<'m, 'a>,
        findings: &mut Vec<Finding>,
    ) -> Result<(), Vec<Finding>> {
        if limit::look() {
            return Ok(());
        }
        let sources = sources(self.root, &dir)?;
        let files = parse(&sources)?;
        let module = Module::new(&files);
        let errors = module.check();
        if !errors.is_empty() {
            return Err(errors);
        }
        let given = arguments(parent, unit, scope, &module, findings);
        self.active.push(dir);
        for given in given {
            let inner = module.scope(&given, scope.base.clone(), path.clone());
            findings.extend(self.check(&module, &inner));
        }
        _ = self.active.pop();
        Ok(())
    }
}

fn report(module: &Module<'_, '_>, evaluator: Evaluator<'_, '_>, findings: &mut Vec<Finding>) {
    findings.extend(
        evaluator
            .problems
            .into_iter()
            .map(|problem| module.error(problem.file, problem.span, problem.message)),
    );
}

type Instance = (Option<(Value, Value)>, Option<Value>);

fn instances<'m, 'a>(unit: &Unit<'m, 'a>, evaluator: &mut Evaluator<'m, 'a>) -> Vec<Instance> {
    let meta = unit.get("count").or_else(|| unit.get("for_each"));
    meta.map_or_else(
        || vec![(None, None)],
        |(file, attribute)| repeat(file, attribute, evaluator),
    )
}

pub(super) fn repeat<'a>(
    file: usize,
    attribute: &Attribute<'a>,
    evaluator: &mut Evaluator<'_, 'a>,
) -> Vec<Instance> {
    let before = evaluator.problems.len();
    _ = evaluator.resolve(file, &attribute.value);
    let value = evaluator.eval(&attribute.value);
    let failed = evaluator.problems.len() > before;
    if attribute.name.text == "count" {
        if matches!(value, Value::Unknown(_)) || (failed && convert(&value, &Type::Number).is_ok())
        {
            return Vec::new();
        }
        let count = value
            .number()
            .filter(|count| *count >= 0.0 && count.fract() == 0.0);
        let Some(count) = count else {
            evaluator.reject(attribute.value.span, "`count` must be a whole number");
            return Vec::new();
        };
        return (0..MAX_INSTANCES)
            .map(f64::from)
            .take_while(|index| *index < count)
            .map(|index| (None, Some(Value::Number(index))))
            .collect();
    }
    let limit = usize::try_from(MAX_INSTANCES).unwrap_or(usize::MAX);
    match value {
        Value::Unknown(kind) if !matches!(kind, Type::Bool | Type::Number | Type::Text) => {
            Vec::new()
        }
        Value::Object(_) | Value::List(_) if failed => Vec::new(),
        Value::Object(items) => items
            .into_iter()
            .take(limit)
            .map(|(key, value)| (Some((Value::Text(key), value)), None))
            .collect(),
        Value::List(items) => items
            .into_iter()
            .take(limit)
            .map(|item| (Some((item.clone(), item)), None))
            .collect(),
        _ => {
            evaluator.reject(attribute.value.span, "`for_each` needs a set or a map");
            Vec::new()
        }
    }
}

fn arguments<'m, 'a>(
    parent: &Module<'m, 'a>,
    unit: &Unit<'m, 'a>,
    scope: &Scope<'m, 'a>,
    child: &Module<'_, '_>,
    findings: &mut Vec<Finding>,
) -> Vec<HashMap<String, Value>> {
    let mut evaluator = Evaluator::new(Some(scope));
    evaluator.inputs = child
        .all("variable")
        .map(|unit| unit.label(0).to_owned())
        .collect();
    evaluator.calls(scope);
    let instances = instances(unit, &mut evaluator);
    let mut known = HashMap::new();
    let mut inputs = Vec::new();
    for variable in child.all("variable") {
        let name = variable.label(0);
        if let Some((file, attribute)) = unit.get(name) {
            _ = known.insert(name.to_owned(), UNKNOWN);
            if evaluator.resolve(file, &attribute.value) {
                inputs.push((name, file, attribute));
            }
        } else if variable.get("default").is_none() {
            _ = known.insert(name.to_owned(), UNKNOWN);
        }
    }
    let mut given = Vec::new();
    for (each, count) in instances {
        evaluator.each = each;
        evaluator.count = count;
        let mut values = known.clone();
        for (name, file, attribute) in &inputs {
            if let Some(value) = evaluator.eval_in(*file, &attribute.value) {
                _ = values.insert((*name).to_owned(), value);
            }
        }
        if given.len() < MAX_CHILDREN && !given.contains(&values) {
            given.push(values);
        }
    }
    report(parent, evaluator, findings);
    given
}
