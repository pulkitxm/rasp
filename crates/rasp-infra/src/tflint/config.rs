use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use regex::Regex;

use super::eval::constant;
use super::rules::RULES;
use super::source::Source;
use super::value::Value;
use crate::Error;
use crate::hcl::ast::{Attribute, Block, Body, Item};
use crate::text::Span;

type Values = BTreeMap<String, Value>;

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

struct Reader<'a> {
    source: &'a Source,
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
            .ok_or_else(|| self.error(attribute.value.span, "expected `true` or `false`"))
    }

    fn text(&self, attribute: &Attribute<'_>) -> Result<String, Error> {
        self.value(attribute)?
            .text()
            .ok_or_else(|| self.error(attribute.value.span, "expected a string"))
    }

    fn list(&self, attribute: &Attribute<'_>) -> Result<Vec<String>, Error> {
        let wrong = || self.error(attribute.value.span, "expected a list of strings");
        match self.value(attribute)? {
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
        match &block.labels[..] {
            [label] => Ok(label.text),
            _ => Err(self.error(
                block.name.span,
                format!("a `{}` block needs one name", block.name.text),
            )),
        }
    }

    fn values(&self, body: &Body<'_>) -> Result<Values, Error> {
        let mut values = Values::new();
        for item in &body.items {
            if let Item::Attribute(attribute) = item {
                _ = values.insert(attribute.name.text.to_owned(), self.value(attribute)?);
            }
        }
        Ok(values)
    }

    fn rule(&self, config: &mut Config, block: &Block<'_>) -> Result<(), Error> {
        let name = self.label(block)?;
        let mut options = self.values(&block.body)?;
        let Some(enabled) = options.remove("enabled").and_then(|value| value.bool()) else {
            return Err(self.error(
                Span::new(block.open.end, block.open.end),
                format!("the rule `{name}` needs `enabled = true` or `enabled = false`"),
            ));
        };
        if name.starts_with("terraform_") && !RULES.iter().any(|rule| rule.name == name) {
            return Err(self.error(block.name.span, format!("the rule `{name}` does not exist")));
        }
        let ignorable = options
            .remove("ignorable")
            .and_then(|value| value.bool())
            .unwrap_or(true);
        let mut blocks = BTreeMap::new();
        for item in &block.body.items {
            if let Item::Block(inner) = item {
                _ = blocks.insert(inner.name.text.to_owned(), self.values(&inner.body)?);
            }
        }
        _ = config.rules.insert(
            name.to_owned(),
            Rule {
                enabled,
                ignorable,
                options,
                blocks,
            },
        );
        Ok(())
    }

    fn plugin(&self, config: &mut Config, block: &Block<'_>) -> Result<(), Error> {
        let name = self.label(block)?;
        let values = self.values(&block.body)?;
        let enabled = values.get("enabled").and_then(Value::bool);
        let Some(enabled) = enabled else {
            return Err(self.error(
                Span::new(block.open.end, block.open.end),
                format!("the plugin `{name}` needs `enabled = true` or `enabled = false`"),
            ));
        };
        if name != "terraform" {
            if enabled {
                config.plugins.push(name.to_owned());
            }
            return Ok(());
        }
        config.enabled = enabled;
        config.preset = match values.get("preset").map(Value::text) {
            None => None,
            Some(Some(preset)) if preset == "all" => Some(Preset::All),
            Some(Some(preset)) if preset == "recommended" => Some(Preset::Recommended),
            Some(_) => {
                return Err(
                    self.error(block.name.span, "the preset must be `all` or `recommended`")
                );
            }
        };
        if config.preset.is_none() && !config.disabled_by_default {
            config.preset = Some(Preset::All);
        }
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
                            return Err(self
                                .error(attribute.value.span, "expected `all`, `local` or `none`"));
                        }
                    }
                }
                "ignore_module" => {
                    if !matches!(self.value(attribute)?, Value::Object(_)) {
                        return Err(self.error(attribute.value.span, "expected an object"));
                    }
                }
                _ => return Err(self.unknown(item, "`config`")),
            }
        }
        Ok(())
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
        blocks.sort_by_key(|block| block.name.text != "config");
        for block in blocks {
            match block.name.text {
                "config" => self.options(&mut config, block)?,
                "rule" => self.rule(&mut config, block)?,
                "plugin" => self.plugin(&mut config, block)?,
                _ => {}
            }
        }
        if config.disabled_by_default
            && !body.items.iter().any(|item| {
                matches!(item, Item::Block(block) if block.name.text == "plugin"
                    && block.labels.first().is_some_and(|label| label.text == "terraform"))
            })
        {
            config.preset = None;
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
            source.parse_json(schema)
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

    pub(super) fn unknown_rules(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .rules
            .iter()
            .filter(|(name, rule)| rule.enabled && !name.starts_with("terraform_"))
            .map(|(name, _)| name.clone())
            .collect();
        names.sort();
        names
    }
}

pub(super) fn pattern(text: &str) -> Result<Regex, String> {
    Regex::new(text).map_err(|_| format!("`{text}` is not a valid regular expression"))
}
