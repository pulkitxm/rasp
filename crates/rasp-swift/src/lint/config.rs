use std::collections::BTreeMap;

use serde_yaml_ng::Value;

use super::commands::ALL;
use super::custom_rules::{CUSTOM_RULES, CustomRule};
use super::options::{Options, Severity, strings};
use super::rules::{RULE_IDS, RULES, Rule, is_known};

#[derive(Clone, Debug)]
enum Selection {
    Only(Vec<String>),
    Default {
        disabled: Vec<String>,
        opt_in: Vec<String>,
    },
}

#[derive(Clone, Debug)]
pub struct Configuration {
    selection: Selection,
    options: BTreeMap<String, Options>,
    custom_rules: Vec<CustomRule>,
    strict: bool,
    lenient: bool,
    pub included: Vec<String>,
    pub excluded: Vec<String>,
    pub parent_config: Option<String>,
    pub child_config: Option<String>,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            selection: Selection::Default {
                disabled: Vec::new(),
                opt_in: Vec::new(),
            },
            options: BTreeMap::new(),
            custom_rules: Vec::new(),
            strict: false,
            lenient: false,
            included: Vec::new(),
            excluded: Vec::new(),
            parent_config: None,
            child_config: None,
        }
    }
}

impl Configuration {
    pub fn from_yaml(text: &str) -> Result<Self, String> {
        let value: Value = serde_yaml_ng::from_str(text).map_err(|error| error.to_string())?;
        let mapping = match &value {
            Value::Mapping(mapping) => mapping,
            Value::Null => return Ok(Self::default()),
            _ => return Err("the configuration is not a mapping".to_owned()),
        };
        let root = Options::new(value.clone());
        let list = |key: &str| root.strings(key).unwrap_or_default();
        let selection = match mapping.get("only_rules") {
            Some(only) => Selection::Only(strings(only).unwrap_or_default()),
            None => Selection::Default {
                disabled: list("disabled_rules"),
                opt_in: list("opt_in_rules"),
            },
        };
        Ok(Self {
            selection,
            options: mapping
                .iter()
                .filter_map(|(key, value)| Some((key.as_str()?, value)))
                .filter(|(key, _)| is_known(key))
                .map(|(key, value)| (key.to_owned(), Options::new(value.clone())))
                .collect(),
            custom_rules: mapping
                .get(CUSTOM_RULES)
                .map_or(Ok(Vec::new()), CustomRule::all)?,
            strict: root.bool("strict", false),
            lenient: root.bool("lenient", false),
            included: list("included"),
            excluded: list("excluded"),
            parent_config: root.string("parent_config").map(str::to_owned),
            child_config: root.string("child_config").map(str::to_owned),
        })
    }

    pub fn merged_with(&self, child: Self) -> Self {
        let mut options = self.options.clone();
        options.extend(child.options);
        let mut custom_rules = self.custom_rules.clone();
        custom_rules.retain(|rule| child.custom_rules.iter().all(|new| new.id != rule.id));
        custom_rules.extend(child.custom_rules);
        Self {
            selection: self.selection.merged_with(child.selection),
            options,
            custom_rules,
            strict: self.strict || child.strict,
            lenient: self.lenient || child.lenient,
            included: self.included.clone(),
            excluded: self.excluded.clone(),
            parent_config: None,
            child_config: None,
        }
    }

    pub fn enabled_rules(&self) -> impl Iterator<Item = &'static Rule> {
        RULES
            .iter()
            .filter(|rule| self.selection.enables(&rule.identifiers(), rule.is_default))
    }

    pub fn enabled_custom_rules(&self) -> impl Iterator<Item = &CustomRule> {
        self.custom_rules
            .iter()
            .filter(|rule| self.selection.enables(&[&rule.id, CUSTOM_RULES], true))
    }

    pub fn custom_rule_ids(&self) -> Vec<&str> {
        self.custom_rules
            .iter()
            .map(|rule| rule.id.as_str())
            .collect()
    }

    pub fn unsupported_rules(&self) -> impl Iterator<Item = &str> {
        let (Selection::Only(names) | Selection::Default { opt_in: names, .. }) = &self.selection;
        names
            .iter()
            .map(String::as_str)
            .filter(|name| RULE_IDS.contains(name) && *name != ALL && *name != CUSTOM_RULES)
            .filter(|name| !RULES.iter().any(|rule| rule.is_named(name)))
    }

    pub fn options(&self, rule: &Rule) -> Options {
        rule.identifiers()
            .iter()
            .find_map(|name| self.options.get(*name))
            .cloned()
            .unwrap_or_default()
    }

    pub const fn reported_severity(&self, severity: Severity) -> Severity {
        if self.strict {
            Severity::Error
        } else if self.lenient {
            Severity::Warning
        } else {
            severity
        }
    }
}

impl Selection {
    fn enables(&self, identifiers: &[&str], is_default: bool) -> bool {
        let is_listed = |names: &[String]| {
            names
                .iter()
                .any(|name| identifiers.contains(&name.as_str()))
        };
        match self {
            Self::Only(only) => is_listed(only),
            Self::Default { disabled, opt_in } => {
                !is_listed(disabled)
                    && (is_default || is_listed(opt_in) || opt_in.iter().any(|name| name == ALL))
            }
        }
    }

    fn merged_with(&self, child: Self) -> Self {
        let Self::Default {
            disabled: child_disabled,
            opt_in: child_opt_in,
        } = child
        else {
            return child;
        };
        let without = |names: &[String], removed: &[String]| -> Vec<String> {
            names
                .iter()
                .filter(|name| !removed.contains(name))
                .cloned()
                .collect()
        };
        match self {
            Self::Only(only) => {
                let mut only = only.clone();
                only.extend(child_opt_in);
                Self::Only(without(&only, &child_disabled))
            }
            Self::Default { disabled, opt_in } => {
                let mut opted = without(opt_in, &child_disabled);
                let mut off = without(disabled, &child_opt_in);
                opted.extend(child_opt_in);
                off.extend(child_disabled);
                Self::Default {
                    disabled: off,
                    opt_in: opted,
                }
            }
        }
    }
}
