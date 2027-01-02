use std::sync::LazyLock;

use rustc_hash::{FxHashMap, FxHashSet};

use super::defaults::{OBSOLETION, PLUGIN_OBSOLETION};
use super::registry::Badge;
use super::value::{Map, Value};

struct Rule {
    warning: bool,
    kind: Kind,
}

struct OldName {
    full: String,
    short: String,
}

enum Kind {
    Renamed {
        old: OldName,
        new: String,
    },
    Removed {
        old: OldName,
        reason: Option<String>,
        alternatives: Vec<String>,
    },
    Split {
        old: OldName,
        alternatives: Vec<String>,
    },
    Extracted {
        old: String,
        department: String,
        gem: String,
    },
    Parameter {
        cop: String,
        parameter: String,
        detail: Map,
    },
    Style {
        cop: String,
        parameter: String,
        detail: Map,
    },
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| rules(&OBSOLETION));

static PLUGIN_RULES: LazyLock<FxHashMap<&str, Vec<Rule>>> = LazyLock::new(|| {
    PLUGIN_OBSOLETION
        .iter()
        .filter_map(|(gem, changes)| Some((gem.as_str(), rules(changes.as_map()?))))
        .collect()
});

fn section<'a>(changes: &'a Map, name: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    changes
        .get(name)
        .and_then(Value::as_map)
        .into_iter()
        .flatten()
}

fn text(value: &Value, key: &str) -> Option<String> {
    Some(value.get(key)?.to_string())
}

fn alternatives(value: &Value) -> Vec<String> {
    let names = value
        .get("alternatives")
        .map(Value::strings)
        .unwrap_or_default();
    names.iter().map(|name| format!("`{name}`")).collect()
}

fn old_name(full: &str) -> OldName {
    OldName {
        full: full.to_owned(),
        short: Badge::parse(full).cop,
    }
}

fn rules(changes: &Map) -> Vec<Rule> {
    let mut rules = Vec::new();
    let warns = |value: &Value| {
        value
            .get("severity")
            .is_some_and(|level| level.is_str("warning"))
    };
    for (old, value) in section(changes, "renamed") {
        let new = text(value, "new_name").unwrap_or_else(|| value.to_string());
        rules.push(Rule {
            warning: warns(value),
            kind: Kind::Renamed {
                old: old_name(old),
                new,
            },
        });
    }
    for (old, value) in section(changes, "removed") {
        rules.push(Rule {
            warning: warns(value),
            kind: Kind::Removed {
                old: old_name(old),
                reason: text(value, "reason"),
                alternatives: alternatives(value),
            },
        });
    }
    for (old, value) in section(changes, "split") {
        let kind = Kind::Split {
            old: old_name(old),
            alternatives: alternatives(value),
        };
        rules.push(Rule {
            warning: false,
            kind,
        });
    }
    for (old, value) in section(changes, "extracted") {
        let department = old.trim_end_matches("/*").to_owned();
        let kind = Kind::Extracted {
            old: old.clone(),
            department,
            gem: value.to_string(),
        };
        rules.push(Rule {
            warning: false,
            kind,
        });
    }
    for (name, style) in [
        ("changed_parameters", false),
        ("changed_enforced_styles", true),
    ] {
        let entries = changes
            .get(name)
            .and_then(Value::as_array)
            .unwrap_or_default();
        for detail in entries.iter().filter_map(Value::as_map) {
            let list = |key: &str| detail.get(key).map(Value::strings).unwrap_or_default();
            for cop in list("cops") {
                for parameter in list("parameters") {
                    let (cop, detail) = (cop.clone(), detail.clone());
                    rules.push(Rule {
                        warning: detail
                            .get("severity")
                            .is_some_and(|level| level.is_str("warning")),
                        kind: if style {
                            Kind::Style {
                                cop,
                                parameter,
                                detail,
                            }
                        } else {
                            Kind::Parameter {
                                cop,
                                parameter,
                                detail,
                            }
                        },
                    });
                }
            }
        }
    }
    rules
}

fn cop_names() -> impl Iterator<Item = &'static str> {
    RULES.iter().filter_map(|rule| match &rule.kind {
        Kind::Renamed { old, .. } | Kind::Removed { old, .. } | Kind::Split { old, .. } => {
            Some(old.full.as_str())
        }
        Kind::Extracted { old, .. } => Some(old.as_str()),
        Kind::Parameter { .. } | Kind::Style { .. } => None,
    })
}

pub(super) fn is_deprecated(name: &str) -> bool {
    static NAMES: LazyLock<FxHashSet<&str>> = LazyLock::new(|| cop_names().collect());
    NAMES.contains(name)
}

pub(super) fn full_old_name(name: &str) -> Option<&'static str> {
    cop_names().find(|old| old.split('/').nth(1) == Some(name))
}

pub(super) fn old_names(name: &str) -> &'static [&'static str] {
    static NAMES: LazyLock<FxHashMap<&str, Vec<&str>>> = LazyLock::new(|| {
        let mut names: FxHashMap<&str, Vec<&str>> = FxHashMap::default();
        for rule in RULES.iter() {
            if let Kind::Renamed { old, new } = &rule.kind {
                names.entry(new).or_default().push(&old.full);
            }
        }
        names
    });
    NAMES.get(name).map_or(&[], Vec::as_slice)
}

#[derive(Default)]
pub(super) struct Messages {
    pub(super) errors: Vec<String>,
    pub(super) warnings: Vec<String>,
}

pub(super) struct Check<'a> {
    pub(super) map: &'a Map,
    pub(super) path: &'a str,
    pub(super) extensions: &'a [String],
    pub(super) is_complete: bool,
    pub(super) target_ruby: &'a dyn Fn() -> f64,
}

impl Check<'_> {
    pub(super) fn run(&self) -> Messages {
        let mut messages = Messages::default();
        let plugins = self.extensions.iter();
        let plugins = plugins.filter_map(|gem| PLUGIN_RULES.get(gem.as_str()));
        for rule in RULES.iter().chain(plugins.flatten()) {
            if let Some(message) = self.message(&rule.kind) {
                let list = if rule.warning {
                    &mut messages.warnings
                } else {
                    &mut messages.errors
                };
                list.push(message);
            }
        }
        messages
    }

    fn has_cop(&self, old: &OldName) -> bool {
        self.map.contains_key(&old.full) || self.map.contains_key(&old.short)
    }

    fn message(&self, kind: &Kind) -> Option<String> {
        let start = match kind {
            Kind::Renamed { old, new } => self.has_cop(old).then(|| {
                let verb = if moved(&old.full, new) {
                    "moved"
                } else {
                    "renamed"
                };
                format!("The `{}` cop has been {verb} to `{new}`.", old.full)
            }),
            Kind::Removed {
                old,
                reason,
                alternatives,
            } => self.has_cop(old).then(|| {
                let base = format!("The `{}` cop has been removed", old.full);
                match reason {
                    Some(reason) => format!("{base} since {}.", chomp(reason)),
                    None if alternatives.is_empty() => format!("{base}."),
                    None => {
                        format!(
                            "{base}. Please use {} instead.",
                            sentence(alternatives, "and/or")
                        )
                    }
                }
            }),
            Kind::Split { old, alternatives } => self.has_cop(old).then(|| {
                format!(
                    "The `{}` cop has been split into {}.",
                    old.full,
                    sentence(alternatives, "and")
                )
            }),
            Kind::Extracted {
                old,
                department,
                gem,
            } => self.extracted(old, department, gem),
            Kind::Parameter {
                cop,
                parameter,
                detail,
            } => {
                return self.parameter(cop, parameter, detail);
            }
            Kind::Style {
                cop,
                parameter,
                detail,
            } => return self.style(cop, parameter, detail),
        }?;
        let path = self.path;
        Some(format!(
            "{start}\n(obsolete configuration found in {path}, please update it)"
        ))
    }

    fn extracted(&self, old: &str, department: &str, gem: &str) -> Option<String> {
        if !self.is_complete || self.extensions.iter().any(|name| name == gem) {
            return None;
        }
        let affected = self.map.keys().filter(|key| {
            key.strip_prefix(department)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        let name = match affected.count() {
            0 => return None,
            1 => format!("`{old}` has"),
            _ => format!("`{department}` cops have"),
        };
        Some(format!("{name} been extracted to the `{gem}` gem."))
    }

    fn parameter(&self, cop: &str, parameter: &str, detail: &Map) -> Option<String> {
        self.map.get(cop)?.get(parameter)?;
        if let Some(minimum) = detail.get("minimum_ruby_version").and_then(Value::as_float)
            && (self.target_ruby)() < minimum
        {
            return None;
        }
        let base = format!(
            "obsolete parameter `{parameter}` (for `{cop}`) found in {}",
            self.path
        );
        let names = alternatives(&Value::Map(detail.clone()));
        Some(match detail.get("alternative") {
            Some(name) => format!("{base}\n`{parameter}` has been renamed to `{name}`."),
            None if names.is_empty() => format!("{base}\n{}", reason(detail)),
            None => {
                format!(
                    "{base}\n`{parameter}` has been renamed to {}.",
                    sentence(&names, "and/or")
                )
            }
        })
    }

    fn style(&self, cop: &str, parameter: &str, detail: &Map) -> Option<String> {
        let value = detail.get("value")?;
        if self.map.get(cop)?.get(parameter)? != value {
            return None;
        }
        let path = self.path;
        let base = format!("obsolete `{parameter}: {value}` (for `{cop}`) found in {path}");
        Some(match detail.get("alternative") {
            Some(name) => {
                format!("{base}\n`{parameter}: {value}` has been renamed to `{parameter}: {name}`.")
            }
            None => format!("{base}\n{}", reason(detail)),
        })
    }
}

fn reason(detail: &Map) -> String {
    detail
        .get("reason")
        .map(|text| chomp(&text.to_string()).to_owned())
        .unwrap_or_default()
}

fn chomp(text: &str) -> &str {
    text.strip_suffix('\n').unwrap_or(text)
}

fn moved(old: &str, new: &str) -> bool {
    let (old, new) = (Badge::parse(old), Badge::parse(new));
    old.department != new.department && old.cop == new.cop
}

fn sentence(items: &[String], connector: &str) -> String {
    match items {
        [] => String::new(),
        [item] => item.clone(),
        [start @ .., last] => format!("{} {connector} {last}", start.join(", ")),
    }
}
