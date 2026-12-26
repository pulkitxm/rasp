use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_yaml_ng::{Mapping, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

fn severity(name: &str) -> Option<Severity> {
    match name {
        "info" => Some(Severity::Info),
        "warning" => Some(Severity::Warning),
        "error" => Some(Severity::Error),
        _ => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rules {
    severities: BTreeMap<String, Severity>,
}

fn setting(value: &Value) -> Option<Option<Severity>> {
    match value {
        Value::Bool(enabled) => Some(enabled.then_some(Severity::Info)),
        Value::String(name) if name == "disable" => Some(None),
        Value::String(name) => Some(Some(severity(name).unwrap_or(Severity::Info))),
        _ => None,
    }
}

impl Rules {
    pub(crate) fn new(options: &Mapping) -> Self {
        let mut rules = Self::default();
        match options.get("linter").and_then(|linter| linter.get("rules")) {
            Some(Value::Sequence(names)) => {
                for name in names.iter().filter_map(Value::as_str) {
                    rules.set(name, Some(Severity::Info));
                }
            }
            Some(Value::Mapping(entries)) => rules.read(entries),
            _ => {}
        }
        let errors = options
            .get("analyzer")
            .and_then(|analyzer| analyzer.get("errors"));
        if let Some(Value::Mapping(errors)) = errors {
            for (name, action) in errors {
                let (Some(name), Some(action)) = (name.as_str(), action_name(action)) else {
                    continue;
                };
                let name = name.to_ascii_lowercase();
                if action == "ignore" || action == "false" {
                    rules.set(&name, None);
                } else if let (Some(known), Some(severity)) =
                    (rules.severities.get_mut(&name), severity(&action))
                {
                    *known = severity;
                }
            }
        }
        rules
    }

    fn read(&mut self, entries: &Mapping) {
        for (name, value) in entries {
            if let (Some(name), Some(setting)) = (name.as_str(), setting(value)) {
                self.set(name, setting);
            } else if let Value::Mapping(group) = value {
                for (name, value) in group {
                    if let (Some(name), Some(setting)) = (name.as_str(), setting(value)) {
                        self.set(name, setting);
                    }
                }
            }
        }
    }

    fn set(&mut self, name: &str, severity: Option<Severity>) {
        let name = name.to_ascii_lowercase();
        _ = match severity {
            Some(severity) => self.severities.insert(name, severity),
            None => self.severities.remove(&name),
        };
    }

    pub fn is_enabled(&self, rule: &str) -> bool {
        self.severities.contains_key(rule)
    }

    pub(crate) fn disable(&mut self, rule: &str) {
        _ = self.severities.remove(rule);
    }

    pub(crate) fn soften(&mut self, rule: &str, severity: Severity) {
        if let Some(known) = self.severities.get_mut(rule) {
            *known = severity.min(*known);
        }
    }

    pub fn severity(&self, rule: &str) -> Severity {
        self.severities.get(rule).copied().unwrap_or(Severity::Info)
    }
}

fn action_name(action: &Value) -> Option<String> {
    match action {
        Value::String(name) => Some(name.to_ascii_lowercase()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Excluded {
    directory: PathBuf,
    globs: Vec<String>,
    patterns: Vec<Regex>,
}

fn class(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<String> {
    let mut class = String::from("[");
    if chars.next_if(|&c| c == '!' || c == '^').is_some() {
        class.push_str("^/");
    }
    loop {
        match chars.next()? {
            ']' => break,
            '-' => class.push('-'),
            '\\' => class.push_str(&regex::escape(&chars.next()?.to_string())),
            c => class.push_str(&regex::escape(&c.to_string())),
        }
    }
    class.push(']');
    Some(class)
}

pub(crate) fn pattern(glob: &str) -> Option<Regex> {
    let mut regex = String::from("^");
    let mut chars = glob.chars().peekable();
    let mut at_boundary = true;
    let mut depth = 0_usize;
    while let Some(c) = chars.next() {
        let was_at_boundary = std::mem::replace(&mut at_boundary, c == '/');
        match c {
            '*' if chars.next_if_eq(&'*').is_some() => {
                if was_at_boundary && chars.next_if_eq(&'/').is_some() {
                    regex.push_str("(?s:.*/)?");
                    at_boundary = true;
                } else {
                    regex.push_str("(?s:.*)");
                }
            }
            '*' => regex.push_str("[^/]*"),
            '?' => regex.push_str("[^/]"),
            '[' => regex.push_str(&class(&mut chars)?),
            '{' => {
                depth += 1;
                regex.push_str("(?:");
            }
            '}' if depth > 0 => {
                depth -= 1;
                regex.push(')');
            }
            ',' if depth > 0 => regex.push('|'),
            '\\' => regex.push_str(&regex::escape(&chars.next()?.to_string())),
            c => regex.push_str(&regex::escape(&c.to_string())),
        }
    }
    regex.push('$');
    Regex::new(&regex).ok()
}

impl PartialEq for Excluded {
    fn eq(&self, other: &Self) -> bool {
        self.directory == other.directory && self.globs == other.globs
    }
}

impl Excluded {
    pub(crate) fn new(directory: &Path, options: &Mapping) -> Self {
        let globs = options
            .get("analyzer")
            .and_then(|analyzer| analyzer.get("exclude"))
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        let globs: Vec<String> = globs.map(str::to_owned).collect();
        Self {
            directory: directory.to_path_buf(),
            patterns: globs.iter().filter_map(|glob| pattern(glob)).collect(),
            globs,
        }
    }

    pub(crate) fn contains(&self, file: &Path) -> bool {
        let Ok(relative) = file.strip_prefix(&self.directory) else {
            return false;
        };
        relative
            .ancestors()
            .filter(|path| !path.as_os_str().is_empty())
            .any(|path| {
                let path = path.to_string_lossy().replace('\\', "/");
                self.patterns.iter().any(|pattern| pattern.is_match(&path))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_yaml_ng::Mapping;

    use super::{Excluded, Rules, Severity};
    use crate::lint::RULES;

    fn options(text: &str) -> Mapping {
        serde_yaml_ng::from_str(text).unwrap()
    }

    #[test]
    fn known_rules() {
        assert!(RULES.is_sorted());
    }

    #[test]
    fn rule_settings() {
        let rules = Rules::new(&options(
            "analyzer:\n  errors:\n    a: error\n    b: ignore\n    g: warning\nlinter:\n  rules:\n    A: true\n    b: true\n    c: false\n    d: warning\n    e: disable\n    group:\n      f: true\n",
        ));
        assert_eq!(rules.severities.keys().collect::<Vec<_>>(), ["a", "d", "f"]);
        assert_eq!(rules.severity("a"), Severity::Error);
        assert_eq!(rules.severity("d"), Severity::Warning);
        assert_eq!(rules.severity("f"), Severity::Info);
    }

    #[test]
    fn excluded_files() {
        let excluded = Excluded::new(
            Path::new("/app"),
            &options(
                "analyzer:\n  exclude: ['build/**', '**/*.g.dart', 'lib/**.x.dart', 'a?/[bc].dart', '{d,e}/f.dart', gen]\n",
            ),
        );
        for file in [
            "/app/build/a/b.dart",
            "/app/a.g.dart",
            "/app/lib/src/a.g.dart",
            "/app/lib/src/a.x.dart",
            "/app/ab/b.dart",
            "/app/e/f.dart",
            "/app/gen/a.dart",
        ] {
            assert!(excluded.contains(Path::new(file)), "{file}");
        }
        for file in [
            "/app/lib/build/a.dart",
            "/app/a/b.dart",
            "/app/ab/d.dart",
            "/other/gen/a.dart",
        ] {
            assert!(!excluded.contains(Path::new(file)), "{file}");
        }
    }
}
