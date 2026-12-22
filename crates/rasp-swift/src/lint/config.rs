use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde_yaml_ng::Value;

use super::baseline::Baseline;
use super::commands::ALL;
use super::custom_rules::{CUSTOM_RULES, CustomRule};
use super::options::{Options, Severity, strings};
use super::reads_of;
use super::rules::{RULE_IDS, RULES, Rule, is_known};

pub const SWIFTLINT_VERSION: &str = "0.65.1";

fn version_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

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
    warnings: Vec<String>,
    strict: bool,
    lenient: bool,
    pub included: Vec<String>,
    pub excluded: Vec<String>,
    pub parent_config: Option<String>,
    pub child_config: Option<String>,
    pub warning_threshold: Option<usize>,
    baseline_path: Option<String>,
    baseline: Option<Arc<Baseline>>,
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
            warnings: Vec::new(),
            strict: false,
            lenient: false,
            included: Vec::new(),
            excluded: Vec::new(),
            parent_config: None,
            child_config: None,
            warning_threshold: None,
            baseline_path: None,
            baseline: None,
        }
    }
}

fn checked_options(name: &str, value: &Value, warnings: &mut Vec<String>) -> Options {
    let Some(rule) = RULES.iter().find(|rule| rule.is_named(name)) else {
        return Options::new(value.clone());
    };
    let reads = reads_of(rule, value);
    if let Some(key) = reads.invalid.first() {
        warnings.push(format!(
            "the option `{key}` of the SwiftLint rule `{name}` has an invalid value, so the rule runs with its default options"
        ));
        return Options::default();
    }
    let keys = value
        .as_mapping()
        .into_iter()
        .flat_map(|mapping| mapping.keys());
    for key in keys.filter_map(Value::as_str) {
        if !reads.known.contains(key) {
            warnings.push(format!(
                "the SwiftLint rule `{name}` has no option `{key}`, so it is ignored"
            ));
        }
    }
    Options::new(value.clone())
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
        if let Some(version) = mapping.get("swiftlint_version").and_then(version_text)
            && version != SWIFTLINT_VERSION
        {
            return Err(format!(
                "rasp follows SwiftLint {SWIFTLINT_VERSION} but configuration specified version {version}"
            ));
        }
        let list = |key: &str| root.strings(key).unwrap_or_default();
        let selection = match mapping.get("only_rules") {
            Some(only) => Selection::Only(strings(only).unwrap_or_default()),
            None => Selection::Default {
                disabled: list("disabled_rules"),
                opt_in: list("opt_in_rules"),
            },
        };
        let mut warnings = Vec::new();
        let options = mapping
            .iter()
            .filter_map(|(key, value)| Some((key.as_str()?, value)))
            .filter(|(key, _)| is_known(key))
            .map(|(key, value)| (key.to_owned(), checked_options(key, value, &mut warnings)))
            .collect();
        Ok(Self {
            selection,
            options,
            warnings,
            custom_rules: mapping
                .get(CUSTOM_RULES)
                .map_or(Ok(Vec::new()), CustomRule::all)?,
            strict: root.bool("strict", false),
            lenient: root.bool("lenient", false),
            included: list("included"),
            excluded: list("excluded"),
            parent_config: root.string("parent_config").map(str::to_owned),
            child_config: root.string("child_config").map(str::to_owned),
            warning_threshold: root.usize("warning_threshold"),
            baseline_path: root.string("baseline").map(str::to_owned),
            baseline: None,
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
            warnings: [self.warnings.clone(), child.warnings].concat(),
            strict: self.strict || child.strict,
            lenient: self.lenient || child.lenient,
            included: self.included.clone(),
            excluded: self.excluded.clone(),
            parent_config: None,
            child_config: None,
            warning_threshold: child.warning_threshold.or(self.warning_threshold),
            baseline_path: child.baseline_path.or_else(|| self.baseline_path.clone()),
            baseline: self.baseline.clone(),
        }
    }

    pub fn read_baseline(&mut self, root: &Path) {
        let Some(path) = &self.baseline_path else {
            return;
        };
        match Baseline::read(&root.join(path)) {
            Ok(baseline) => self.baseline = Some(Arc::new(baseline)),
            Err(error) => self.warnings.push(format!(
                "cannot read the SwiftLint baseline {path}, so every finding is reported: {error}"
            )),
        }
    }

    pub fn baseline(&self) -> Option<&Baseline> {
        self.baseline.as_deref()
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

    pub fn warnings(&self) -> &[String] {
        &self.warnings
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

#[cfg(test)]
mod tests {
    use super::Configuration;

    fn warnings(text: &str) -> Vec<String> {
        let config = Configuration::from_yaml(text).expect("the configuration is valid");
        config.warnings().to_vec()
    }

    #[test]
    fn known_options_give_no_warning() {
        let text = "line_length: {warning: 40, ignores_comments: true}\nnesting: {type_level: 2}\n";
        assert!(warnings(text).is_empty());
        assert!(warnings("line_length: 100\nforce_cast: error\n").is_empty());
    }

    #[test]
    fn an_unknown_option_is_named() {
        assert_eq!(
            warnings("line_length: {ignores_comment: true}"),
            ["the SwiftLint rule `line_length` has no option `ignores_comment`, so it is ignored"]
        );
    }

    #[test]
    fn an_invalid_value_restores_the_defaults() {
        assert_eq!(
            warnings("line_length: {warning: wide}"),
            [
                "the option `warning` of the SwiftLint rule `line_length` has an invalid value, \
                 so the rule runs with its default options"
            ]
        );
    }
}
