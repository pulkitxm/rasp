use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use regex::Regex;

use super::eval::constant;
use super::source::Source;
use super::value::{Type, Value, convert};
use crate::Error;
use crate::hcl::ast::{Attribute, Block, Body, Expr, ExprKind, Item, Part};
use crate::text::Span;

type Values = BTreeMap<String, Value>;

const VERSION: [u64; 3] = [0, 66, 0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Recommended,
    All,
    Explicit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    All,
    Recommended,
}

#[derive(Debug, Default)]
struct Rule {
    enabled: bool,
    ignorable: bool,
    options: Values,
    blocks: BTreeMap<String, Values>,
}

#[derive(Debug)]
pub(super) struct Config {
    preset: Option<Preset>,
    enabled: bool,
    disabled_by_default: bool,
    rules: HashMap<String, Rule>,
    pub(super) calls: bool,
    pub(super) varfiles: Vec<String>,
    pub(super) variables: Vec<String>,
    pub(super) plugins: Vec<String>,
    pub(super) unknown: Vec<(String, usize, usize)>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            preset: Some(Preset::Recommended),
            enabled: true,
            disabled_by_default: false,
            rules: HashMap::new(),
            calls: true,
            varfiles: Vec::new(),
            variables: Vec::new(),
            plugins: Vec::new(),
            unknown: Vec::new(),
        }
    }
}

fn schema(path: &[&str]) -> Option<usize> {
    match path {
        ["rule" | "plugin"] => Some(1),
        ["config" | "tflint"]
        | [
            "rule",
            "check" | "data" | "locals" | "module" | "output" | "resource" | "variable",
        ] => Some(0),
        _ => None,
    }
}

fn place(value: &Expr<'_>) -> Span {
    match &value.kind {
        ExprKind::Template(template) => match template.parts.first() {
            Some(Part::Literal(part)) => part.span,
            Some(_) => value.span,
            None => Span::new(value.span.end, value.span.end),
        },
        _ => value.span,
    }
}

struct Reader<'a> {
    source: &'a Source,
}

fn values(body: &Body<'_>) -> Values {
    body.items
        .iter()
        .filter_map(|item| match item {
            Item::Attribute(attribute) => Some((
                attribute.name.text.to_owned(),
                constant(&attribute.value).unwrap_or(Value::Unknown(Type::Any)),
            )),
            Item::Block(_) => None,
        })
        .filter(|(name, _)| !matches!(name.as_str(), "enabled" | "ignorable"))
        .collect()
}

impl Reader<'_> {
    fn error(&self, span: Span, message: impl Into<String>) -> Error {
        let (line, column) = self.source.position(span.start);
        Error {
            line,
            column,
            message: message.into(),
        }
    }

    fn value(&self, attribute: &Attribute<'_>) -> Result<Value, Error> {
        constant(&attribute.value).map_err(|problems| {
            let (span, message) = problems
                .into_iter()
                .next()
                .unwrap_or((attribute.value.span, String::new()));
            self.error(span, message)
        })
    }

    fn bool(&self, attribute: &Attribute<'_>) -> Result<bool, Error> {
        self.value(attribute)?
            .bool()
            .ok_or_else(|| self.error(place(&attribute.value), "expected `true` or `false`"))
    }

    fn text(&self, attribute: &Attribute<'_>) -> Result<String, Error> {
        self.value(attribute)?
            .text()
            .ok_or_else(|| self.error(place(&attribute.value), "expected a string"))
    }

    fn list(&self, attribute: &Attribute<'_>) -> Result<Vec<String>, Error> {
        let wrong = || self.error(place(&attribute.value), "expected a list of strings");
        match self.value(attribute)? {
            Value::Null => Ok(Vec::new()),
            Value::List(items) => items
                .iter()
                .map(Value::text)
                .collect::<Option<_>>()
                .ok_or_else(wrong),
            _ => Err(wrong()),
        }
    }

    fn unknown(&self, item: &Item<'_>, place: &str) -> Error {
        let name = match item {
            Item::Attribute(attribute) => attribute.name,
            Item::Block(block) => block.name,
        };
        self.error(
            name.span,
            format!("`{}` is not an option of {place}", name.text),
        )
    }

    fn label<'b>(&self, block: &Block<'b>) -> Result<&'b str, Error> {
        let wrong = match &block.labels[..] {
            [label] => return Ok(label.text),
            [_, second, ..] => second.span,
            [] => block.open,
        };
        Err(self.error(
            wrong,
            format!("a `{}` block needs one name", block.name.text),
        ))
    }

    fn label_free(&self, block: &Block<'_>) -> Result<(), Error> {
        match block.labels.first() {
            Some(label) => Err(self.error(
                label.span,
                format!("a `{}` block has no name", block.name.text),
            )),
            None => Ok(()),
        }
    }

    fn enabled(&self, block: &Block<'_>) -> Result<bool, Error> {
        self.flag(block, "enabled")?.ok_or_else(|| {
            self.error(
                block.open,
                format!("a `{}` block needs `enabled`", block.name.text),
            )
        })
    }

    fn flag(&self, block: &Block<'_>, name: &str) -> Result<Option<bool>, Error> {
        block
            .body
            .items
            .iter()
            .find_map(|item| match item {
                Item::Attribute(attribute) if attribute.name.text == name => {
                    Some(self.bool(attribute))
                }
                _ => None,
            })
            .transpose()
    }

    fn rule(&self, config: &mut Config, block: &Block<'_>) -> Result<(), Error> {
        let name = self.label(block)?;
        let enabled = self.enabled(block)?;
        let ignorable = self.flag(block, "ignorable")?.unwrap_or(true);
        if !super::has_rule(name) {
            if name.starts_with("terraform_") {
                return Err(
                    self.error(block.name.span, format!("the rule `{name}` does not exist"))
                );
            }
            let (line, column) = self.source.position(block.name.span.start);
            config.unknown.push((name.to_owned(), line, column));
        }
        let mut blocks = BTreeMap::new();
        for item in &block.body.items {
            if let Item::Block(inner) = item {
                _ = blocks.insert(inner.name.text.to_owned(), values(&inner.body));
            }
        }
        _ = config.rules.insert(
            name.to_owned(),
            Rule {
                enabled,
                ignorable,
                options: values(&block.body),
                blocks,
            },
        );
        Ok(())
    }

    fn plugin(&self, config: &mut Config, block: &Block<'_>) -> Result<(), Error> {
        let name = self.label(block)?;
        let enabled = self.enabled(block)?;
        if name != "terraform" {
            if enabled {
                config.plugins.push(name.to_owned());
            }
            return Ok(());
        }
        config.enabled = enabled;
        if !enabled {
            return Ok(());
        }
        let known = ["enabled", "preset", "version", "source", "signing_key"];
        let wrong = block.body.items.iter().find(|item| match item {
            Item::Attribute(attribute) => !known.contains(&attribute.name.text),
            Item::Block(_) => true,
        });
        if let Some(item) = wrong {
            return Err(self.unknown(item, "the plugin `terraform`"));
        }
        config.preset = match values(&block.body).get("preset").map(Value::text) {
            None => None,
            Some(Some(preset)) if preset == "all" => Some(Preset::All),
            Some(Some(preset)) if preset == "recommended" => Some(Preset::Recommended),
            Some(_) => {
                return Err(
                    self.error(block.name.span, "the preset must be `all` or `recommended`")
                );
            }
        };
        Ok(())
    }

    fn options(&self, config: &mut Config, block: &Block<'_>) -> Result<(), Error> {
        for item in &block.body.items {
            let Item::Attribute(attribute) = item else {
                return Err(self.unknown(item, "`config`"));
            };
            match attribute.name.text {
                "disabled_by_default" => config.disabled_by_default = self.bool(attribute)?,
                "force" => _ = self.bool(attribute)?,
                "format" | "plugin_dir" => _ = self.text(attribute)?,
                "varfile" => config.varfiles = self.list(attribute)?,
                "variables" => config.variables = self.list(attribute)?,
                "call_module_type" => {
                    config.calls = match self.text(attribute)?.as_str() {
                        "all" | "local" => true,
                        "none" => false,
                        _ => {
                            return Err(self.error(
                                place(&attribute.value),
                                "expected `all`, `local` or `none`",
                            ));
                        }
                    }
                }
                "ignore_module" => {
                    let wrong = match self.value(attribute)? {
                        Value::Object(items) => items.values().any(|item| item.bool().is_none()),
                        value => value != Value::Null,
                    };
                    if wrong {
                        return Err(self.error(place(&attribute.value), "expected an object"));
                    }
                }
                _ => return Err(self.unknown(item, "`config`")),
            }
        }
        Ok(())
    }

    fn required(&self, block: &Block<'_>) -> Result<(), Error> {
        let wanted = block.body.items.iter().find_map(|item| match item {
            Item::Attribute(attribute) if attribute.name.text == "required_version" => {
                Some(attribute)
            }
            _ => None,
        });
        let Some(wanted) = wanted else {
            return Ok(());
        };
        let text = self.text(wanted)?;
        if super::rules::allows(&text, &VERSION) == Some(true) {
            return Ok(());
        }
        let own = VERSION.map(|part| part.to_string()).join(".");
        let message = format!("rasp follows tflint {own}, and `required_version` is `{text}`");
        Err(self.error(place(&wanted.value), message))
    }

    fn config(&self, body: &Body<'_>) -> Result<Config, Error> {
        let mut config = Config::default();
        let mut blocks = Vec::new();
        for item in &body.items {
            match item {
                Item::Block(block)
                    if matches!(block.name.text, "config" | "rule" | "plugin" | "tflint") =>
                {
                    blocks.push(block);
                }
                _ => return Err(self.unknown(item, "this file")),
            }
        }
        for block in &blocks {
            if matches!(block.name.text, "config" | "tflint") {
                self.label_free(block)?;
            } else {
                _ = self.label(block)?;
            }
        }
        let mut tflint = blocks.iter().filter(|block| block.name.text == "tflint");
        if let Some(second) = tflint.nth(1) {
            return Err(self.error(second.name.span, "only one `tflint` block is possible"));
        }
        for block in blocks {
            match block.name.text {
                "config" => self.options(&mut config, block)?,
                "rule" => self.rule(&mut config, block)?,
                "plugin" => self.plugin(&mut config, block)?,
                "tflint" => self.required(block)?,
                _ => {}
            }
        }
        let chosen = body.items.iter().any(|item| {
            matches!(item, Item::Block(block) if block.name.text == "plugin"
                && block.labels.first().is_some_and(|label| label.text == "terraform"))
        });
        if config.disabled_by_default && !chosen {
            config.preset = None;
        } else if config.preset.is_none() && !config.disabled_by_default {
            config.preset = Some(Preset::All);
        }
        let disabled = body.items.iter().find_map(|item| match item {
            Item::Block(block) if !config.enabled && block.name.text == "rule" => block
                .labels
                .first()
                .filter(|label| label.text.starts_with("terraform_")),
            _ => None,
        });
        if let Some(label) = disabled {
            return Err(self.error(
                label.span,
                format!("the rule `{}` needs the plugin `terraform`", label.text),
            ));
        }
        Ok(config)
    }
}

impl Config {
    pub(super) fn read(path: &Path, text: &str) -> Result<Self, Error> {
        let source = Source::new(path.display().to_string(), text.to_owned());
        let tree = if source.is_json() {
            source.parse_json(schema, |_, _| {})
        } else {
            source.parse()
        }
        .map_err(|findings| {
            findings.into_iter().next().map_or_else(
                || Error {
                    line: 1,
                    column: 1,
                    message: String::new(),
                },
                |finding| Error {
                    line: finding.line,
                    column: finding.column,
                    message: finding.message,
                },
            )
        })?;
        let config = Reader { source: &source }.config(&tree.body)?;
        super::rules::check(&config).map_err(|message| Error {
            line: 1,
            column: 1,
            message,
        })?;
        Ok(config)
    }

    pub(super) fn is_enabled(&self, name: &str, level: Level) -> bool {
        if !self.enabled {
            return false;
        }
        if let Some(rule) = self.rules.get(name) {
            return rule.enabled;
        }
        match self.preset {
            Some(Preset::All) => level != Level::Explicit,
            Some(Preset::Recommended) => level == Level::Recommended,
            None => false,
        }
    }

    pub(super) fn is_ignorable(&self, name: &str) -> bool {
        self.rules.get(name).is_none_or(|rule| rule.ignorable)
    }

    pub(super) fn is_active(&self, rule: &str) -> bool {
        self.enabled && self.rules.get(rule).is_some_and(|rule| rule.enabled)
    }

    pub(super) fn check(&self, rule: &str, known: &[(&str, Type)]) -> Result<(), String> {
        let Some(found) = self.rules.get(rule).filter(|_| self.is_active(rule)) else {
            return Ok(());
        };
        if let Some(name) = found.blocks.keys().next() {
            return Err(format!("`{name}` is not a block of the rule `{rule}`"));
        }
        for (name, value) in &found.options {
            let Some((_, kind)) = known.iter().find(|(known, _)| known == name) else {
                return Err(format!("`{name}` is not an option of the rule `{rule}`"));
            };
            let wrong = matches!(value, Value::Null | Value::Unknown(_));
            if wrong || convert(value, kind).is_err() {
                return Err(format!("wrong value for `{name}` in the rule `{rule}`"));
            }
        }
        Ok(())
    }

    fn option(&self, rule: &str, name: &str) -> Option<&Value> {
        self.rules.get(rule)?.options.get(name)
    }

    pub(super) fn flag(&self, rule: &str, name: &str, default: bool) -> bool {
        self.option(rule, name)
            .and_then(Value::bool)
            .unwrap_or(default)
    }

    pub(super) fn text(&self, rule: &str, name: &str) -> Option<String> {
        self.option(rule, name)?.text()
    }

    pub(super) fn list(&self, rule: &str, name: &str) -> Option<Vec<String>> {
        match self.option(rule, name)? {
            Value::List(items) => items.iter().map(Value::text).collect(),
            _ => None,
        }
    }

    pub(super) fn section(&self, rule: &str, block: Option<&str>) -> Option<&Values> {
        let rule = self.rules.get(rule)?;
        match block {
            None => Some(&rule.options),
            Some(name) => rule.blocks.get(name),
        }
    }
}

pub(super) fn pattern(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|_| format!("`{text}` is not a valid regular expression"))
}
