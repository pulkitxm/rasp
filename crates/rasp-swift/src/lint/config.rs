use std::collections::BTreeMap;
use std::path::Path;

use serde_yaml_ng::{Mapping, Value};

use super::baseline::Baseline;
use super::commands::ALL;
use super::config_file::CONFIG_FILE_NAME;
use super::custom_rules::{CUSTOM_RULES, CustomRule};
use super::options::{Options, Severity, strings};
use super::reads_of;
use super::report::Accepted;
use super::rules::{RULE_IDS, RULES, Rule, SUPERFLUOUS_DISABLE_COMMAND, is_known};
use super::scope::absolute;

pub const SWIFTLINT_VERSION: &str = "0.65.1";
const GLOBAL_KEYS: [&str; 22] = [
    "allow_zero_lintable_files",
    "analyzer_rules",
    "baseline",
    "cache_path",
    "check_for_updates",
    "child_config",
    "disabled_rules",
    "enabled_rules",
    "excluded",
    "included",
    "indentation",
    "lenient",
    "only_rules",
    "opt_in_rules",
    "parent_config",
    "remote_timeout",
    "remote_timeout_if_cached",
    "reporter",
    "strict",
    "swiftlint_version",
    "warning_threshold",
    "write_baseline",
];

fn version_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn with_environment(value: &mut Value) {
    match value {
        Value::String(text) if text.contains("${") => {
            for (name, content) in std::env::vars_os() {
                if let (Some(name), Some(content)) = (name.to_str(), content.to_str()) {
                    *text = text.replace(&format!("${{{name}}}"), content);
                }
            }
        }
        Value::Sequence(items) => items.iter_mut().for_each(with_environment),
        Value::Mapping(mapping) => mapping
            .iter_mut()
            .for_each(|(_, value)| with_environment(value)),
        _ => {}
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
    contradiction: Option<String>,
    broken_rules: Vec<String>,
    replaces_contradiction: bool,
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
            contradiction: None,
            broken_rules: Vec::new(),
            replaces_contradiction: false,
        }
    }
}

fn entries(key: &str, value: &Value, warnings: &mut Vec<String>) -> Vec<String> {
    let values = match value {
        Value::Null => return Vec::new(),
        Value::Sequence(values) => values.as_slice(),
        value => std::slice::from_ref(value),
    };
    let entries: Vec<_> = values.iter().filter_map(strings).flatten().collect();
    if values.iter().any(|value| strings(value).is_none()) {
        warnings.push(format!(
            "`{key}` has an entry that is not a text, so rasp ignores that entry"
        ));
    }
    entries
}

fn is_custom_rule(mapping: &Mapping, name: &str) -> bool {
    mapping
        .get(CUSTOM_RULES)
        .and_then(Value::as_mapping)
        .is_some_and(|rules| rules.contains_key(name))
}

fn unknown_names(mapping: &Mapping) -> Vec<String> {
    let mut unknown = Vec::new();
    for name in mapping.keys().filter_map(Value::as_str) {
        if !GLOBAL_KEYS.contains(&name) && !is_known(name) {
            unknown.push(format!(
                "`{name}` is neither an option nor a rule of SwiftLint, so it is ignored"
            ));
        }
    }
    for key in [
        "only_rules",
        "disabled_rules",
        "opt_in_rules",
        "enabled_rules",
    ] {
        let names = mapping
            .get(key)
            .map_or_default(|names| entries(key, names, &mut Vec::new()));
        for name in names {
            let is_all = name == ALL && key != "only_rules" && key != "disabled_rules";
            if !is_all && !is_known(&name) && !is_custom_rule(mapping, &name) {
                unknown.push(format!(
                    "`{key}` names `{name}`, which is not a rule of SwiftLint, so it is ignored"
                ));
            }
        }
    }
    unknown
}

fn contradiction(mapping: &Mapping) -> Option<String> {
    let is_filled = |key: &str| {
        mapping
            .get(key)
            .is_some_and(|names| !entries(key, names, &mut Vec::new()).is_empty())
    };
    if is_filled("only_rules")
        && ["disabled_rules", "opt_in_rules", "enabled_rules"]
            .into_iter()
            .any(is_filled)
    {
        return Some(
            "`disabled_rules` and `opt_in_rules` cannot be used together with `only_rules`"
                .to_owned(),
        );
    }
    RULES.iter().find_map(|rule| {
        let identifiers = rule.identifiers();
        let names: Vec<_> = identifiers
            .iter()
            .filter(|name| mapping.contains_key(**name))
            .collect();
        match names[..] {
            [first, second, ..] => Some(format!("`{first}` and `{second}` are the same rule")),
            _ => None,
        }
    })
}

const REPAIRED_BY_FORMATTER: [&str; 28] = [
    "closing_brace",
    "closure_parameter_position",
    "colon",
    "comma",
    "control_statement",
    "duplicate_imports",
    "empty_parentheses_with_trailing_closure",
    "function_name_whitespace",
    "implicit_getter",
    "leading_whitespace",
    "line_length",
    "no_fallthrough_only",
    "no_space_in_method_call",
    "opening_brace",
    "private_over_fileprivate",
    "redundant_void_return",
    "return_arrow_whitespace",
    "statement_position",
    "switch_case_alignment",
    "syntactic_sugar",
    "trailing_comma",
    "trailing_newline",
    "trailing_semicolon",
    "trailing_whitespace",
    "unused_optional_binding",
    "vertical_parameter_alignment",
    "vertical_whitespace",
    "void_return",
];

const RULES_WITHOUT_SEVERITY: [&str; 10] = [
    "cyclomatic_complexity",
    "expiring_todo",
    "file_length",
    "function_parameter_count",
    "identifier_name",
    "large_tuple",
    "line_length",
    "nesting",
    "type_body_length",
    "type_name",
];

const RULES_THAT_IGNORE_SEVERITY: [&str; 5] = [
    "closure_body_length",
    "enum_case_associated_values_count",
    "function_body_length",
    "generic_type_name",
    "missing_docs",
];

const RULES_WITH_PLAIN_SEVERITY: [&str; 2] = ["deployment_target", "file_header"];

const RULES_WITH_LEVELS_ONLY: [&str; 3] = [
    "closure_body_length",
    "enum_case_associated_values_count",
    "function_body_length",
];

const RULES_WITH_OPTIONS_ONLY: [&str; 9] = [
    "deployment_target",
    "expiring_todo",
    "file_header",
    "generic_type_name",
    "identifier_name",
    "missing_docs",
    "nesting",
    "required_enum_case",
    "type_name",
];

fn checked_options(name: &str, value: &Value, warnings: &mut Vec<String>) -> Option<Options> {
    let Some(rule) = RULES.iter().find(|rule| rule.is_named(name)) else {
        return Some(Options::new(value.clone()));
    };
    let mut reads = reads_of(rule, value);
    if RULES_WITHOUT_SEVERITY.contains(&rule.id) {
        _ = reads.known.remove("severity");
    }
    if RULES_WITHOUT_SEVERITY
        .iter()
        .chain(&RULES_THAT_IGNORE_SEVERITY)
        .any(|id| *id == rule.id)
    {
        _ = reads.invalid.remove("severity");
    }
    let has_other_options = [&reads, &reads_of(rule, &Value::Null)]
        .into_iter()
        .flat_map(|reads| &reads.known)
        .any(|key| key != "severity");
    let has_severity = |value: &Value| {
        value
            .as_str()
            .is_some_and(|name| Severity::from_name(name).is_some())
    };
    let is_number = |value: &Value| value.as_i64().is_some();
    let is_valid = match value {
        Value::Mapping(mapping) => {
            let severity = mapping.get("severity");
            if has_other_options {
                !RULES_WITH_PLAIN_SEVERITY.contains(&rule.id) || severity.is_none_or(has_severity)
            } else {
                severity.is_some_and(has_severity)
            }
        }
        value if RULES_WITH_LEVELS_ONLY.contains(&rule.id) => {
            let levels = value.as_sequence();
            is_number(value)
                || levels.is_some_and(|list| !list.is_empty() && list.iter().all(is_number))
        }
        value => {
            !RULES_WITH_OPTIONS_ONLY.contains(&rule.id)
                && (has_severity(value) || has_other_options && !value.is_string())
        }
    };
    if !is_valid {
        warnings.push(format!(
            "the SwiftLint rule `{name}` has an invalid value, so it runs with its default options"
        ));
        return None;
    }
    if let Some(key) = reads.invalid.first() {
        warnings.push(format!(
            "the option `{key}` of the SwiftLint rule `{name}` has an invalid value, so the rule runs with its default options"
        ));
        return None;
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
    Some(Options::new(value.clone()))
}

impl Configuration {
    pub fn from_yaml(text: &str) -> Result<Self, String> {
        let mut value: Value = serde_yaml_ng::from_str(text).map_err(|error| error.to_string())?;
        apply_merge_keys(&mut value);
        if text.contains("${") {
            with_environment(&mut value);
        }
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
        let mut warnings = unknown_names(mapping);
        let mut list = |key: &str| {
            mapping
                .get(key)
                .map_or_default(|value| entries(key, value, &mut warnings))
        };
        let only = list("only_rules");
        let selection = if only.is_empty() {
            Selection::Default {
                disabled: list("disabled_rules"),
                opt_in: list(if mapping.contains_key("opt_in_rules") {
                    "opt_in_rules"
                } else {
                    "enabled_rules"
                }),
            }
        } else {
            Selection::Only(only)
        };
        let included = list("included");
        let excluded = list("excluded");
        let options = mapping
            .iter()
            .filter_map(|(key, value)| Some((key.as_str()?, value)))
            .filter(|(key, _)| is_known(key))
            .filter_map(|(key, value)| {
                Some((key.to_owned(), checked_options(key, value, &mut warnings)?))
            })
            .collect();
        let mut broken_rules = Vec::new();
        let custom_rules = mapping
            .get(CUSTOM_RULES)
            .map_or_default(|rules| CustomRule::all(rules, &mut broken_rules));
        Ok(Self {
            selection,
            options,
            warnings,
            custom_rules,
            contradiction: contradiction(mapping),
            broken_rules,
            replaces_contradiction: false,
            strict: root.bool("strict", false),
            lenient: root.bool("lenient", false),
            included,
            excluded,
            parent_config: root.string("parent_config").map(str::to_owned),
            child_config: root.string("child_config").map(str::to_owned),
            warning_threshold: root.usize("warning_threshold"),
            baseline_path: root.string("baseline").map(str::to_owned),
        })
    }

    pub fn placed_in(mut self, directory: &Path) -> Self {
        for entry in self.included.iter_mut().chain(&mut self.excluded) {
            *entry = absolute(directory, entry);
        }
        self.baseline_path = self
            .baseline_path
            .map(|baseline| absolute(directory, &baseline));
        self
    }

    pub fn checked(self) -> Result<Self, String> {
        if self.strict && self.lenient {
            return Err("strict and lenient cannot both be true".to_owned());
        }
        self.contradiction.clone().map_or(Ok(self), Err)
    }

    pub fn instead_of_contradiction(reason: &str) -> Self {
        Self {
            warnings: vec![format!(
                "{reason}, so SwiftLint ignores {CONFIG_FILE_NAME} and uses its default configuration; `rasp lint --fix` changes no Swift file it applies to until that is repaired"
            )],
            replaces_contradiction: true,
            ..Self::default()
        }
    }

    pub const fn replaces_contradiction(&self) -> bool {
        self.replaces_contradiction
    }

    pub fn broken_rules(&self) -> &[String] {
        &self.broken_rules
    }

    pub fn contradiction(&self) -> Option<&str> {
        self.contradiction.as_deref()
    }

    pub fn add_warnings(&mut self, warnings: Vec<String>) {
        self.warnings.extend(warnings);
    }

    pub fn with_child_file(self, child: Self) -> Self {
        let without = |entries: &[String], removed: &[String]| -> Vec<String> {
            entries
                .iter()
                .filter(|entry| !removed.contains(entry))
                .cloned()
                .collect()
        };
        Self {
            included: [
                without(&self.included, &child.excluded),
                child.included.clone(),
            ]
            .concat(),
            excluded: [
                without(&self.excluded, &child.included),
                child.excluded.clone(),
            ]
            .concat(),
            strict: child.strict,
            lenient: child.lenient,
            warning_threshold: self
                .warning_threshold
                .into_iter()
                .chain(child.warning_threshold)
                .min(),
            baseline_path: child.baseline_path.clone(),
            ..self.with_nested(child)
        }
    }

    pub fn with_nested(&self, nested: Self) -> Self {
        let mut options = self.options.clone();
        options.extend(nested.options);
        let mut custom_rules = self.custom_rules.clone();
        custom_rules.retain(|rule| nested.custom_rules.iter().all(|new| new.id != rule.id));
        custom_rules.extend(nested.custom_rules);
        Self {
            selection: self.selection.merged_with(nested.selection),
            options,
            custom_rules,
            warnings: [self.warnings.clone(), nested.warnings].concat(),
            strict: self.strict,
            lenient: self.lenient,
            included: Vec::new(),
            excluded: Vec::new(),
            parent_config: None,
            child_config: None,
            warning_threshold: None,
            baseline_path: None,
            contradiction: None,
            broken_rules: [self.broken_rules.clone(), nested.broken_rules].concat(),
            replaces_contradiction: self.replaces_contradiction,
        }
    }

    pub fn read_baseline(&mut self) -> Option<Baseline> {
        let path = self.baseline_path.as_ref()?;
        Baseline::read(Path::new(path))
            .map_err(|error| {
                self.warnings.push(format!(
                    "cannot read the SwiftLint baseline {path}, so every finding is reported: {error}"
                ));
            })
            .ok()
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

    fn names(&self, rule: &Rule) -> bool {
        let (Selection::Only(named) | Selection::Default { opt_in: named, .. }) = &self.selection;
        rule.identifiers()
            .iter()
            .any(|name| self.options.contains_key(*name) || named.iter().any(|own| own == name))
    }

    pub fn accepted_from_formatter(&self, rule: &Rule, written: Accepted) -> Accepted {
        if self.names(rule) {
            Accepted::default()
        } else {
            written
        }
    }

    pub fn may_be_repaired_by_formatter(&self, rule: &Rule) -> bool {
        REPAIRED_BY_FORMATTER.contains(&rule.id)
            && !RULES
                .iter()
                .any(|known| known.id == SUPERFLUOUS_DISABLE_COMMAND && self.names(known))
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

fn apply_merge_keys(value: &mut Value) {
    match value {
        Value::Sequence(list) => list.iter_mut().for_each(apply_merge_keys),
        Value::Mapping(mapping) => {
            mapping.values_mut().for_each(apply_merge_keys);
            let merged = match mapping.remove("<<") {
                Some(Value::Sequence(list)) => list,
                Some(value) => vec![value],
                None => return,
            };
            for (key, value) in merged
                .into_iter()
                .filter_map(|value| match value {
                    Value::Mapping(mapping) => Some(mapping),
                    _ => None,
                })
                .flatten()
            {
                _ = mapping.entry(key).or_insert(value);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Configuration;
    use crate::lint::options::Severity;

    fn warnings(text: &str) -> Vec<String> {
        let config = Configuration::from_yaml(text).expect("the configuration is valid");
        config.warnings().to_vec()
    }

    #[test]
    fn known_options_give_no_warning() {
        let text = "line_length: {warning: 40, ignores_comments: true}\nnesting: {type_level: 2}\n";
        assert!(warnings(text).is_empty());
        assert!(warnings("line_length: 100\nforce_cast: error\n").is_empty());
        let rule = "optional_data_string_conversion";
        let text = format!("{rule}: {{include_implicit_init: true, allow_implicit_init: true}}\n");
        assert!(warnings(&text).is_empty());
    }

    #[test]
    fn an_unknown_option_is_named() {
        assert_eq!(
            warnings("line_length: {ignores_comment: true}"),
            ["the SwiftLint rule `line_length` has no option `ignores_comment`, so it is ignored"]
        );
    }

    #[test]
    fn a_name_that_an_option_does_not_know_is_invalid() {
        for options in [
            "vertical_whitespace_between_cases: {separation: sometimes}",
            "todo: {only: [TODO, HACK]}",
            "file_types_order: {order: [main]}",
            "deployment_target: {iOS_deployment_target: new}",
            "nesting: {type_level: deep}",
            "expiring_todo: {date_delimiters: {opening: 1}}",
            "required_enum_case: {P: {success: 1}}",
            "missing_docs: {warning: [secret]}",
        ] {
            let rule = options.split(':').next().unwrap_or_default();
            let found = warnings(&format!("only_rules: [{rule}]\n{options}\n"));
            assert_eq!(found.len(), 1, "{options}: {found:?}");
            assert!(found[0].contains("has an invalid value"), "{found:?}");
        }
    }

    #[test]
    fn a_merged_mapping_gives_its_options() {
        let text = "x: &a {warning: 40}\ny: &b\n  <<: *a\n  error: 45\nline_length:\n  <<: [*b, 3]\n  error: 300\n";
        let config = Configuration::from_yaml(text).expect("the configuration is valid");
        let source = format!("// {}\n", "a b ".repeat(11));
        let found = crate::lint::lint(Path::new("a.swift"), &source, &config);
        let found = found.expect("the source is valid");
        let found = found.iter().find(|found| found.rule == "line_length");
        assert_eq!(found.map(|found| found.severity), Some(Severity::Warning));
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

    #[test]
    fn only_true_and_false_are_booleans() {
        for value in ["yes", "on", "'true'"] {
            let text = format!("line_length: {{ignores_comments: {value}}}");
            assert_eq!(warnings(&text).len(), 1, "{value}");
        }
    }

    #[test]
    fn a_rule_without_options_takes_only_a_severity() {
        for value in [
            "~",
            "[warning]",
            "{severity: {severity: warning}}",
            "loud",
            "{}",
        ] {
            assert_eq!(
                warnings(&format!("force_cast: {value}")).len(),
                1,
                "{value}"
            );
        }
        for value in ["warning", "Error", "{severity: warning}"] {
            assert!(
                warnings(&format!("force_cast: {value}")).is_empty(),
                "{value}"
            );
        }
        for text in [
            "identifier_name: {severity: error}",
            "identifier_name: warning",
            "colon: loud",
            "function_body_length: 5.5",
            "line_length: {severity: loud, warning: 10}",
            "function_body_length: warning",
            "file_header: {severity: {severity: error}}",
        ] {
            assert_eq!(warnings(text).len(), 1, "{text}");
        }
        assert!(warnings("function_body_length: 60").is_empty());
        assert!(warnings("trailing_whitespace: {severity: {severity: error}}").is_empty());
    }

    #[test]
    fn a_severity_that_a_rule_ignores_keeps_its_other_options() {
        for (rule, options) in [
            ("line_length", "{severity: loud, warning: 5}"),
            ("function_body_length", "{severity: loud, warning: 1}"),
        ] {
            let config = Configuration::from_yaml(&format!("{rule}: {options}")).unwrap();
            let source = "func call() {\n  one()\n  two()\n  three()\n}\n";
            let found = crate::lint::lint(Path::new("a.swift"), source, &config).unwrap();
            assert!(found.iter().any(|found| found.rule == rule), "{rule}");
        }
    }
}
