use std::collections::BTreeMap;

use serde_yaml_ng::Value;

use super::options::{Options, strings};
use super::rules::{RULES, Rule};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Configuration {
    pub only_rules: Option<Vec<String>>,
    pub disabled_rules: Vec<String>,
    pub opt_in_rules: Vec<String>,
    pub options: BTreeMap<String, Options>,
}

impl Configuration {
    pub fn from_yaml(text: &str) -> Result<Self, String> {
        let value: Value = serde_yaml_ng::from_str(text).map_err(|error| error.to_string())?;
        let mapping = match value {
            Value::Mapping(mapping) => mapping,
            Value::Null => return Ok(Self::default()),
            _ => return Err("the configuration is not a mapping".to_owned()),
        };
        let list = |key: &str| mapping.get(key).and_then(strings);
        Ok(Self {
            only_rules: list("only_rules"),
            disabled_rules: list("disabled_rules").unwrap_or_default(),
            opt_in_rules: list("opt_in_rules").unwrap_or_default(),
            options: mapping
                .iter()
                .filter_map(|(key, value)| {
                    Some((key.as_str()?.to_owned(), Options::new(value.clone())))
                })
                .collect(),
        })
    }

    pub fn enabled_rules(&self) -> impl Iterator<Item = &'static Rule> {
        RULES.iter().filter(|rule| self.is_enabled(rule))
    }

    fn is_enabled(&self, rule: &Rule) -> bool {
        let is_listed = |names: &[String]| {
            names
                .iter()
                .any(|name| name == super::commands::ALL || rule.is_named(name))
        };
        match &self.only_rules {
            Some(only) => is_listed(only),
            None => {
                !is_listed(&self.disabled_rules)
                    && (rule.is_default || is_listed(&self.opt_in_rules))
            }
        }
    }

    pub fn options(&self, rule: &Rule) -> Options {
        rule.identifiers()
            .iter()
            .find_map(|name| self.options.get(*name))
            .cloned()
            .unwrap_or_default()
    }
}
