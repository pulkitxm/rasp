use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::Finding;
use super::annotation::Annotations;
use super::config::Config;
use super::eval::{Evaluator, Scope, UNKNOWN, constant};
use super::expression::{references, start};
use super::pool::Pool;
use super::rules::is_constraint;
use super::source::{File, Source, read};
use super::types;
use super::value::{Type, Value, convert, type_of};
use crate::hcl::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Part};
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
    pub(super) overridden: bool,
}

impl<'m, 'a> Unit<'m, 'a> {
    fn new(file: usize, block: &'m Block<'a>) -> Self {
        let mut unit = Self {
            file,
            block,
            attributes: Vec::new(),
            blocks: Vec::new(),
            overridden: false,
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
        self.overridden = true;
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
    pub(super) whole: bool,
}

fn alias(unit: &Unit<'_, '_>) -> Option<String> {
    quoted(&unit.get("alias")?.1.value)
}

impl<'m, 'a> Module<'m, 'a> {
    pub(super) fn new(files: &'m [File<'a>], whole: bool) -> Self {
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
        Self {
            files,
            units,
            whole,
        }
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
        self.files.iter().enumerate().flat_map(|(index, file)| {
            limit::at(&file.source.path);
            file.values().into_iter().map(move |value| (index, value))
        })
    }

    pub(super) fn scope(
        &self,
        given: &HashMap<String, Value>,
        base: PathBuf,
        path: String,
    ) -> Scope<'m, 'a> {
        let mut scope = Scope::new(base, path);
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
        self.add_locals(&mut scope);
        for unit in self.all("module") {
            for (file, attribute) in &unit.attributes {
                scope.add_call(*file, attribute);
            }
        }
        scope
    }

    fn add_locals(&self, scope: &mut Scope<'m, 'a>) {
        for unit in self.all("locals") {
            for (file, attribute) in &unit.attributes {
                _ = scope
                    .locals
                    .insert(attribute.name.text, (*file, &attribute.value));
            }
        }
    }

    pub(super) fn open_scope(&self) -> Scope<'m, 'a> {
        let mut scope = Scope::default();
        scope.open = true;
        for unit in self.all("variable") {
            let value = Value::Unknown(self.type_of(unit));
            _ = scope.variables.insert(unit.label(0).to_owned(), value);
        }
        self.add_locals(&mut scope);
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

    pub(super) fn type_of(&self, unit: &Unit<'m, 'a>) -> Type {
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
            for block in blocks(&file.tree.body) {
                self.check_block(index, block, &mut findings);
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
        if let Some(finding) = self.wrong_names(file, block, wanted) {
            findings.push(finding);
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

    fn wrong_names(&self, file: usize, block: &Block<'a>, wanted: usize) -> Option<Finding> {
        let name = block.name.text;
        let names = if wanted == 1 { "name" } else { "names" };
        if let Some(extra) = block.labels.get(wanted) {
            let message = format!("a `{name}` block takes {wanted} {names}");
            return Some(self.error(file, extra.span, message));
        }
        (block.labels.len() < wanted).then(|| {
            let message = format!("a `{name}` block needs {wanted} {names}");
            self.error(file, block.open, message)
        })
    }

    pub(super) fn check_names(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for (index, file) in self.files.iter().enumerate() {
            for block in blocks(&file.tree.body) {
                let wanted = match block.name.text {
                    "data" | "ephemeral" => 2,
                    "provider" | "check" => 1,
                    "terraform" => 0,
                    "variable" => block.labels.len(),
                    _ => continue,
                };
                findings.extend(self.wrong_names(index, block, wanted));
                for inner in blocks(&block.body) {
                    let wanted = match (block.name.text, inner.name.text) {
                        ("check", "data") => 2,
                        ("terraform", "backend") => 1,
                        ("terraform", "required_providers") | ("variable", "validation") => 0,
                        _ => continue,
                    };
                    findings.extend(self.wrong_names(index, inner, wanted));
                }
            }
        }
        findings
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

    pub(super) fn is_json(&self, file: usize) -> bool {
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
                let value = constant(&attribute.value).unwrap_or_else(|_| Value::list(Vec::new()));
                self.check_version(file, attribute, &value, &mut findings);
            }
        }
        for unit in self.all("module") {
            if let Some((file, attribute)) = unit.get("version") {
                let mut evaluator = Evaluator::new(Some(scope));
                let value = evaluator.eval_in(file, &attribute.value);
                let problems = evaluator.problems.into_iter();
                findings.extend(
                    problems.map(|found| self.error(found.file, found.span, found.message)),
                );
                let value = value.unwrap_or(UNKNOWN);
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
        !limit::step()
            && unit.block.name.text == known.block.name.text
            && labels(unit) == labels(known)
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

fn listed(root: &Path, dir: &Path) -> Result<Vec<OsString>, Vec<Finding>> {
    let failed = |error: std::io::Error| {
        vec![Finding {
            path: super::slashed(dir),
            ..super::nowhere(format!("the directory cannot be read: {error}"))
        }]
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(root.join(dir)).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        names.push(entry.file_name());
    }
    names.sort();
    Ok(names)
}

const BACKUPS: &[&str] = &[
    "~", ".bak", ".old", ".orig", ".rej", ".save", ".swo", ".swp",
];

#[must_use]
pub fn is_partial(name: &str) -> bool {
    if name.starts_with('.') || BACKUPS.iter().any(|end| name.ends_with(end)) {
        return false;
    }
    let is_generated = name.contains(".tf.") && !name.ends_with(".tf.json");
    let is_tofu = [".tofu", ".tofu.json"]
        .iter()
        .any(|end| name.ends_with(end));
    is_generated || is_tofu || name.starts_with("terragrunt.hcl")
}

fn sources(root: &Path, dir: &Path) -> Result<(Vec<Source>, bool), Vec<Finding>> {
    let mut names = listed(root, dir)?;
    let whole = !names.iter().any(|name| is_partial(&name.to_string_lossy()));
    names.retain(|name| {
        is_terraform(&name.to_string_lossy()) && !root.join(dir).join(name).is_dir()
    });
    Ok((load(root, dir, &names)?, whole))
}

fn is_terraform(name: &str) -> bool {
    let hidden = name.starts_with('.') || name.ends_with('~');
    let backup = name.starts_with('#') && name.ends_with('#');
    let plain = name.strip_suffix(".json").unwrap_or(name);
    !hidden && !backup && plain.strip_suffix(".tf").is_some()
}

fn load(root: &Path, dir: &Path, names: &[OsString]) -> Result<Vec<Source>, Vec<Finding>> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for name in names {
        match read(&root.join(dir).join(name), super::slashed(&dir.join(name))) {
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

fn parse(sources: &[Source]) -> Result<Vec<File<'_>>, Vec<Finding>> {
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
    let mut automatic = listed(root, dir)?;
    automatic.retain(|name| {
        let name = name.to_string_lossy();
        let plain = name.strip_suffix(".json").unwrap_or(&name);
        plain.strip_suffix(".auto.tfvars").is_some()
    });
    let mut names = Vec::new();
    if root.join(dir).join("terraform.tfvars").is_file() {
        names.push("terraform.tfvars".into());
    }
    names.extend(automatic);
    names.extend(config.varfiles.iter().map(OsString::from));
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
        source.parse_json(|_| None, |_, _| {})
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

pub(super) type Loaded<'l, 'm, 'a> = HashMap<PathBuf, Option<&'l Module<'m, 'a>>>;

#[derive(Debug, Clone, Copy)]
pub(super) struct Store<'l, 'm, 'a> {
    pub(super) sources: &'a Pool<Vec<Source>>,
    pub(super) files: &'m Pool<Vec<File<'a>>>,
    pub(super) modules: &'l Pool<Module<'m, 'a>>,
}

impl<'l, 'm, 'a> Store<'l, 'm, 'a> {
    pub(super) fn load(self, root: &Path, dir: &Path) -> Result<&'l Module<'m, 'a>, Vec<Finding>> {
        let full = || vec![super::nowhere("too many modules".to_owned())];
        let (sources, whole) = sources(root, dir)?;
        let sources = self.sources.add(sources).ok_or_else(full)?;
        let files = self.files.add(parse(sources)?).ok_or_else(full)?;
        let module = self
            .modules
            .add(Module::new(files, whole))
            .ok_or_else(full)?;
        let errors = module.check();
        if errors.is_empty() {
            Ok(module)
        } else {
            Err(errors)
        }
    }
}

struct Active {
    dir: PathBuf,
    real: Option<PathBuf>,
    call: Option<Finding>,
}

type Height = Option<usize>;

struct Visit {
    depth: usize,
    height: Height,
}

fn above(known: Height, inner: Height) -> Height {
    known.zip(inner).map(|(known, inner)| known.max(inner + 1))
}

pub(super) struct Calls<'c, 'l, 'm, 'a> {
    root: &'c Path,
    follow: bool,
    store: Store<'l, 'm, 'a>,
    active: Vec<Active>,
    real: HashMap<PathBuf, Option<PathBuf>>,
    loaded: Loaded<'l, 'm, 'a>,
    visited: HashMap<(PathBuf, u64), Vec<Visit>>,
    circle: bool,
    caller: String,
    reported: HashSet<Finding>,
    findings: Vec<Finding>,
}

fn fingerprint(values: &HashMap<String, Value>) -> u64 {
    let mut names: Vec<_> = values.iter().collect();
    names.sort_by_key(|(name, _)| *name);
    let mut state = DefaultHasher::new();
    for (name, value) in names {
        name.hash(&mut state);
        value.mark(&mut state);
    }
    state.finish()
}

impl<'c, 'l, 'm, 'a> Calls<'c, 'l, 'm, 'a> {
    pub(super) fn new(root: &'c Path, follow: bool, store: Store<'l, 'm, 'a>, dir: &Path) -> Self {
        let mut calls = Self {
            root,
            follow,
            store,
            active: Vec::new(),
            real: HashMap::new(),
            loaded: HashMap::new(),
            visited: HashMap::new(),
            circle: false,
            caller: String::new(),
            reported: HashSet::new(),
            findings: Vec::new(),
        };
        let real = calls.real(dir);
        calls.active.push(Active {
            dir: dir.to_path_buf(),
            real,
            call: None,
        });
        calls
    }

    pub(super) fn run(
        mut self,
        module: &Module<'m, 'a>,
        scope: &Scope<'m, 'a>,
    ) -> Result<Loaded<'l, 'm, 'a>, Vec<Finding>> {
        _ = self.check(module, scope);
        if self.findings.is_empty() {
            Ok(self.loaded)
        } else {
            Err(self.findings)
        }
    }

    fn add(&mut self, finding: Finding) {
        if !self.reported.contains(&finding) {
            _ = self.reported.insert(finding.clone());
            self.findings.push(finding);
        }
    }

    fn report(&mut self, module: &Module<'_, '_>, evaluator: Evaluator<'_, '_>) {
        for problem in evaluator.problems {
            self.add(module.error(problem.file, problem.span, problem.message));
        }
    }

    fn real(&mut self, dir: &Path) -> Option<PathBuf> {
        if let Some(real) = self.real.get(dir) {
            return real.clone();
        }
        let path = self.root.join(dir);
        let real = path.is_dir().then(|| path.canonicalize().unwrap_or(path));
        _ = self.real.insert(dir.to_path_buf(), real.clone());
        real
    }

    fn check(&mut self, module: &Module<'m, 'a>, scope: &Scope<'m, 'a>) -> Height {
        let mut below = Some(0);
        let last: HashMap<&str, &Unit<'m, 'a>> = module
            .all("module")
            .map(|unit| (unit.label(0), unit))
            .collect();
        let mut units: Vec<_> = module.all("module").collect();
        units.sort_by_key(|unit| unit.label(0));
        for unit in units {
            if limit::look() {
                break;
            }
            if self.active.len() == 1
                && let Some(file) = module.files.get(unit.file)
            {
                file.source.path.clone_into(&mut self.caller);
            }
            limit::at(&self.caller);
            if let Some(target) = last.get(unit.label(0))
                && !self.call(module, unit, target, scope, &mut below)
            {
                break;
            }
        }

        below
    }

    fn call(
        &mut self,
        module: &Module<'m, 'a>,
        unit: &Unit<'m, 'a>,
        target: &Unit<'m, 'a>,
        scope: &Scope<'m, 'a>,
        below: &mut Height,
    ) -> bool {
        let place = |message| {
            let span = module.span(target.file, target.block);
            module.error(target.file, span, message)
        };
        let Some((file, attribute)) = target.get("source") else {
            self.add(place("this module has no `source`".to_owned()));
            return true;
        };
        let mut evaluator = Evaluator::new(Some(scope));
        let Some(source) = evaluator.eval_in(file, &attribute.value) else {
            self.report(module, evaluator);
            return true;
        };
        let Some(source) = source.text() else {
            if !matches!(source, Value::Unknown(_)) {
                self.add(module.error(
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
        let Some(dir) = self
            .active
            .last()
            .map(|active| normal(&active.dir.join(&source)))
        else {
            return true;
        };
        let deep = self.active.len() > MAX_CALLS;
        let real = self.real(&dir);
        if deep || real.is_none() {
            let reason = if deep {
                format!("the modules call each other through more than {MAX_CALLS} levels")
            } else {
                format!("the module directory `{source}` cannot be used")
            };
            self.add(place(reason));
            *below = above(*below, (!deep).then_some(0));
            return !deep;
        }
        *below = above(*below, Some(0));
        let next = Active {
            dir,
            real,
            call: Some(place(String::new())),
        };
        let path = super::slashed(&normal(&Path::new(&scope.module).join(&source)));
        let path = if path.is_empty() {
            ".".to_owned()
        } else {
            path
        };
        self.child(next, &path, (module, unit, scope), below)
    }

    fn load(&mut self, dir: &Path) -> Option<&'l Module<'m, 'a>> {
        if let Some(module) = self.loaded.get(dir) {
            return *module;
        }
        let module = self.store.load(self.root, dir);
        let module = module
            .map_err(|errors| errors.into_iter().for_each(|error| self.add(error)))
            .ok();
        _ = self.loaded.insert(dir.to_path_buf(), module);
        module
    }

    fn child(
        &mut self,
        next: Active,
        path: &str,
        (parent, unit, scope): (&Module<'m, 'a>, &Unit<'m, 'a>, &Scope<'m, 'a>),
        below: &mut Height,
    ) -> bool {
        let Some(module) = self.load(&next.dir) else {
            return true;
        };
        let given = self.arguments(parent, unit, scope, module);
        let circle = self
            .active
            .iter()
            .position(|active| active.dir == next.dir || active.real == next.real);
        if let Some(start) = circle {
            if given.is_empty() {
                return true;
            }
            self.report_circle(start, &next);
            return false;
        }
        let depth = self.active.len();
        let keys: Vec<_> = given
            .iter()
            .map(|given| (next.dir.clone(), fingerprint(given)))
            .collect();
        self.active.push(next);
        for (given, key) in given.into_iter().zip(keys) {
            let known = self.visited.get(&key).into_iter().flatten().find(|visit| {
                visit.depth == depth
                    || visit
                        .height
                        .is_some_and(|height| depth + height <= MAX_CALLS)
            });
            if let Some(known) = known {
                *below = above(*below, known.height);
                continue;
            }
            let inner = module.scope(&given, scope.base.clone(), path.to_owned());
            let height = self.check(module, &inner);
            let visit = Visit { depth, height };
            self.visited.entry(key).or_default().push(visit);
            *below = above(*below, height);
        }
        _ = self.active.pop();
        true
    }

    fn report_circle(&mut self, start: usize, next: &Active) {
        if std::mem::replace(&mut self.circle, true) {
            return;
        }
        let shown = |active: &Active| {
            let dir = super::slashed(&active.dir);
            format!("`{}`", if dir.is_empty() { "." } else { &dir })
        };
        let mut names: Vec<String> = self.active.iter().skip(start).map(shown).collect();
        names.extend(names.first().cloned());
        let message = if names.len() > 2 {
            format!(
                "these modules call each other in a circle: {}",
                names.join(" -> ")
            )
        } else {
            "this module calls itself, which Terraform cannot install".to_owned()
        };
        let calls: Vec<Finding> = self
            .active
            .iter()
            .skip(1)
            .chain([next])
            .filter_map(|active| active.call.clone())
            .collect();
        let place = calls
            .iter()
            .chain(calls.get(start..).unwrap_or_default().iter().cycle())
            .nth(MAX_CALLS);
        if let Some(place) = place.cloned() {
            self.add(Finding { message, ..place });
        }
    }

    fn arguments(
        &mut self,
        parent: &Module<'m, 'a>,
        unit: &Unit<'m, 'a>,
        scope: &Scope<'m, 'a>,
        child: &Module<'_, '_>,
    ) -> Vec<HashMap<String, Value>> {
        limit::at(&self.caller);
        let mut evaluator = Evaluator::new(Some(scope));
        evaluator.inputs = child
            .all("variable")
            .map(|unit| unit.label(0).to_owned())
            .collect();
        evaluator.report_calls(scope);
        let instances = instances(unit, &mut evaluator);
        let mut arguments = HashMap::new();
        for (file, attribute) in &unit.attributes {
            _ = arguments
                .entry(attribute.name.text)
                .or_insert((*file, *attribute));
        }
        let mut known = HashMap::new();
        let mut inputs = Vec::new();
        for variable in child.all("variable") {
            let name = variable.label(0);
            if let Some((file, attribute)) = arguments.get(name) {
                _ = known.insert(name.to_owned(), UNKNOWN);
                if evaluator.resolve(*file, &attribute.value) {
                    inputs.push((name, *file, *attribute));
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
        self.report(parent, evaluator);
        given
    }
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
    _ = evaluator.resolve(file, &attribute.value);
    let before = evaluator.problems.len();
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
        Value::Object(items) => Rc::unwrap_or_clone(items)
            .into_iter()
            .take(limit)
            .map(|(key, value)| (Some((Value::Text(key), value)), None))
            .collect(),
        Value::List(items) => Rc::unwrap_or_clone(items)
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

fn blocks<'t, 'a>(body: &'t Body<'a>) -> impl Iterator<Item = &'t Block<'a>> {
    body.items.iter().filter_map(|item| match item {
        Item::Block(block) => Some(block),
        Item::Attribute(_) => None,
    })
}
