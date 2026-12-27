use super::obsoletion::{Check, is_deprecated};
use super::registry::{DEPARTMENTS, is_cop, is_department};
use super::value::{Map, Value};
use super::{ConfigError, similar};
use crate::cops::Cops;

const COMMON: [&str; 12] = [
    "Exclude",
    "Include",
    "Severity",
    "inherit_mode",
    "AutoCorrect",
    "StyleGuide",
    "Details",
    "Enabled",
    "Reference",
    "References",
    "Safe",
    "SafeAutoCorrect",
];
const INTERNAL: [&str; 10] = [
    "Description",
    "StyleGuide",
    "Preview",
    "VersionAdded",
    "VersionChanged",
    "VersionRemoved",
    "Reference",
    "References",
    "Safe",
    "SafeAutoCorrect",
];
const NEW_COPS: [&str; 3] = ["pending", "disable", "enable"];
const SEVERITIES: [&str; 6] = [
    "info",
    "refactor",
    "convention",
    "warning",
    "error",
    "fatal",
];

pub(super) struct Validator<'a> {
    pub(super) map: &'a Map,
    pub(super) path: &'a str,
    pub(super) extensions: &'a [String],
    pub(super) is_complete: bool,
    pub(super) defaults: &'a Map,
    pub(super) target_ruby: &'a dyn Fn() -> f64,
}

#[derive(Default)]
pub(super) struct Findings {
    pub(super) warnings: Vec<String>,
    pub(super) unknown: Vec<String>,
}

fn invalid<T>(message: String) -> Result<T, ConfigError> {
    Err(ConfigError::Invalid(message))
}

impl Validator<'_> {
    pub(super) fn run(&self, accept_unknown: bool) -> Result<Findings, ConfigError> {
        check_values(self.map, "")?;
        self.reject_conflicting_safety()?;
        let mut findings = Findings::default();
        let (known, unknown): (Vec<&String>, Vec<&String>) = self
            .map
            .keys()
            .partition(|name| self.defaults.contains_key(*name));
        let mut sections = Vec::new();
        for name in known {
            sections.push((name.as_str(), self.section(name)?));
        }
        self.check_obsoletions(&mut findings)?;
        findings.unknown = unknown_cops(&unknown);
        if !findings.unknown.is_empty() {
            let cops = Cops::with_extensions(self.extensions);
            findings.unknown.retain(|name| !cops.contains(name));
        }
        if !findings.unknown.is_empty() && !accept_unknown {
            let messages = findings.unknown.iter().map(|name| self.unrecognized(name));
            return invalid(messages.collect::<Vec<_>>().join("\n"));
        }
        self.check_all_cops()?;
        for (name, section) in &sections {
            findings
                .warnings
                .extend(unsupported_parameters(self.defaults, name, section));
        }
        for (name, section) in &sections {
            self.check_styles(name, section)?;
        }
        self.check_syntax_cop()?;
        let all_cops = |key: &str| self.all_cops(key).is_some_and(Value::truthy);
        if all_cops("DisabledByDefault") && all_cops("EnabledByDefault") {
            return invalid(
                "Cops cannot be both enabled by default and disabled by default".into(),
            );
        }
        Ok(findings)
    }

    fn all_cops(&self, key: &str) -> Option<&Value> {
        self.map.get("AllCops")?.get(key)
    }

    fn section(&self, name: &str) -> Result<&Map, ConfigError> {
        let path = self.path;
        match &self.map[name] {
            Value::Map(section) => Ok(section),
            Value::Nil => invalid(format!("empty section \"{name}\" found in {path}")),
            other => invalid(format!(
                "The configuration for \"{name}\" in {path} is not a Hash.\n\nFound: {}\n",
                other.inspect()
            )),
        }
    }

    fn reject_conflicting_safety(&self) -> Result<(), ConfigError> {
        for (name, section) in self.map {
            if section.get("Safe").is_some_and(Value::is_false)
                && section.get("SafeAutoCorrect").is_some_and(Value::is_true)
            {
                return invalid(format!(
                    "Unsafe cops cannot have a safe autocorrection (section {name} in {})",
                    self.path
                ));
            }
        }
        Ok(())
    }

    fn check_obsoletions(&self, findings: &mut Findings) -> Result<(), ConfigError> {
        let messages = Check {
            map: self.map,
            path: self.path,
            extensions: self.extensions,
            is_complete: self.is_complete,
            target_ruby: self.target_ruby,
        }
        .run();
        if !messages.errors.is_empty() {
            return invalid(messages.errors.join("\n"));
        }
        if !messages.warnings.is_empty() {
            findings
                .warnings
                .push(format!("Warning: {}", messages.warnings.join("\n")));
        }
        Ok(())
    }

    fn unrecognized(&self, name: &str) -> String {
        let path = self.path;
        let hint = self
            .suggestion(name)
            .map_or_else(String::new, |hint| format!("\n{hint}"));
        format!("unrecognized cop or department {name} found in {path}{hint}")
    }

    fn suggestion(&self, name: &str) -> Option<String> {
        let cops = self.defaults.keys().filter(|name| name.contains('/'));
        let names: Vec<&str> = DEPARTMENTS
            .into_iter()
            .chain(cops.map(String::as_str))
            .collect();
        let similar = similar::corrections(name, &names);
        (!similar.is_empty()).then(|| format!("Did you mean `{}`?", similar.join("`, `")))
    }

    fn check_all_cops(&self) -> Result<(), ConfigError> {
        let path = self.path;
        let named = |value: &Value, names: &[&str]| names.iter().any(|name| value.is_str(name));
        if let Some(value) = self.all_cops("NewCops")
            && *value != Value::Nil
            && !named(value, &NEW_COPS)
        {
            return invalid(format!(
                "invalid {value} for `NewCops` found in {path}\nValid choices are: {}",
                NEW_COPS.join(", ")
            ));
        }
        for (name, section) in self.map.iter().filter(|(name, _)| is_department(name)) {
            let Some(value) = section.get("NewCops") else {
                continue;
            };
            let version = match value {
                Value::Nil | Value::Int(_) | Value::Float(_) => true,
                Value::Str(text) => text
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
                _ => false,
            };
            if name != "AllCops" && !version && !named(value, &NEW_COPS) {
                return invalid(format!(
                    "invalid {value} for `NewCops` found in {path}\nValid choices for a department \
                     are: {}, or a version string like '1.50'",
                    NEW_COPS.join(", ")
                ));
            }
        }
        if let Some(value) = self.all_cops("FailLevel")
            && *value != Value::Nil
            && !SEVERITIES.contains(&value.to_string().as_str())
        {
            return invalid(format!(
                "invalid {value} for `FailLevel` found in {path}\nValid choices are: {}",
                SEVERITIES.join(", ")
            ));
        }
        if let Some(value) = self.all_cops("Preview")
            && !matches!(value, Value::Nil | Value::Bool(_))
        {
            return invalid(format!(
                "invalid {value} for `Preview` found in {path}\nValid choices are: true, false"
            ));
        }
        Ok(())
    }

    fn check_styles(&self, name: &str, section: &Map) -> Result<(), ConfigError> {
        let default = |key: &str| self.defaults.get(name)?.get(key);
        for (key, style) in section
            .iter()
            .filter(|(key, _)| key.starts_with("Enforced"))
        {
            let supported = key
                .replacen("Enforced", "Supported", 1)
                .replacen("Style", "Styles", 1);
            let Some(valid) = default(&supported).and_then(Value::as_array) else {
                continue;
            };
            let several = default("AllowMultipleStyles").is_some_and(Value::truthy)
                && style
                    .as_array()
                    .is_some_and(|styles| styles.iter().all(|style| valid.contains(style)));
            if !valid.contains(style) && !several {
                let valid: Vec<String> = valid.iter().map(ToString::to_string).collect();
                return invalid(format!(
                    "invalid {key} '{style}' for {name} found in {}\nValid choices are: {}",
                    self.path,
                    valid.join(", ")
                ));
            }
        }
        Ok(())
    }

    fn check_syntax_cop(&self) -> Result<(), ConfigError> {
        let section = self.map.get("Lint/Syntax").and_then(Value::as_map);
        let default = self.defaults.get("Lint/Syntax");
        let changed = section
            .into_iter()
            .flatten()
            .any(|(key, value)| default.and_then(|default| default.get(key)) != Some(value));
        if changed {
            return invalid(format!(
                "configuration for Lint/Syntax cop found in {}\n\
                 It's not possible to disable this cop.",
                self.path
            ));
        }
        Ok(())
    }
}

fn unknown_cops(names: &[&String]) -> Vec<String> {
    let unknown = names.iter().filter(|name| {
        !is_cop(name)
            && !is_department(name)
            && !is_deprecated(name)
            && name.as_str() != "inherit_mode"
    });
    unknown.map(|name| (*name).clone()).collect()
}

fn check_values(map: &Map, parent: &str) -> Result<(), ConfigError> {
    for (key, value) in map {
        if let Value::Map(inner) = value {
            check_values(inner, key)?;
        }
        let Value::Str(text) = value else { continue };
        let expected = match key.as_str() {
            "Enabled"
                if !["pending", "preview", "override_department"].contains(&text.as_str()) =>
            {
                "a boolean"
            }
            "AutoCorrect" if !["always", "contextual", "disabled"].contains(&text.as_str()) => {
                "`always`, `contextual`, `disabled`, or a boolean"
            }
            "References" => "an array of strings",
            _ => continue,
        };
        return invalid(format!(
            "Property {key} of {parent} cop is supposed to be {expected} and {text} is not."
        ));
    }
    Ok(())
}

fn unsupported_parameters(defaults: &Map, name: &str, section: &Map) -> Vec<String> {
    let Some(default) = defaults.get(name).and_then(Value::as_map) else {
        return Vec::new();
    };
    section
        .keys()
        .filter(|key| {
            !COMMON.contains(&key.as_str())
                && !default.contains_key(*key)
                && !(*key == "Description" && name != "AllCops")
        })
        .map(|key| {
            let supported: Vec<&str> = default
                .keys()
                .map(String::as_str)
                .filter(|key| !INTERNAL.contains(key))
                .collect();
            format!(
                "Warning: {name} does not support {key} parameter.\n\n\
                 Supported parameters are:\n\n  - {}\n",
                supported.join("\n  - ")
            )
        })
        .collect()
}
