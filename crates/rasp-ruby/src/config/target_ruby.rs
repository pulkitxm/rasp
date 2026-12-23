use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::environment::Environment;
use super::gems::{GemVersion, Requirement};
use super::path::{find_upwards, join, names, parents, relative};
use super::value::{Value, float_text};
use super::yaml::re;
use super::{ConfigError, Map};
use crate::ast::{Child, Node};
use crate::kind::Kind;

const KNOWN: [f64; 15] = [
    2.0, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 3.0, 3.1, 3.2, 3.3, 3.4, 4.0, 4.1,
];
const DEFAULT: f64 = 2.7;

#[derive(Clone, Debug)]
pub(super) struct TargetRuby {
    pub(super) version: f64,
    pub(super) source: String,
}

pub(super) struct Lookup<'a> {
    pub(super) environment: &'a Environment,
    pub(super) all_cops: Option<&'a Map>,
    pub(super) loaded_path: Option<&'a str>,
    pub(super) base_dir: &'a str,
    pub(super) cwd: &'a str,
    pub(super) project_root: Option<&'a str>,
}

impl Lookup<'_> {
    pub(super) fn find(&self) -> Result<TargetRuby, ConfigError> {
        let found = |version: f64, source: String| Ok(TargetRuby { version, source });
        if let Some(text) = self.environment.get("RUBOCOP_TARGET_RUBY_VERSION") {
            let name = "`RUBOCOP_TARGET_RUBY_VERSION` environment variable";
            return found(leading_float(text), name.to_owned());
        }
        let configured = self.all_cops.and_then(|map| map.get("TargetRubyVersion"));
        if let Some(value) = configured.filter(|value| **value != Value::Nil) {
            let version = match value {
                Value::Str(text) => leading_float(text),
                other => other.as_float().ok_or_else(|| {
                    ConfigError::Invalid(format!(
                        "`TargetRubyVersion` is not a version: {}",
                        other.inspect()
                    ))
                })?,
            };
            let path = self
                .loaded_path
                .map(|path| smart_path(path, self.cwd))
                .unwrap_or_default();
            return found(
                version,
                format!("`TargetRubyVersion` parameter (in {path})"),
            );
        }
        if let Some(path) = self.gemspec()
            && let Some(version) = gemspec_version(&path)?
        {
            return found(
                version,
                format!("`required_ruby_version` parameter (in {path})"),
            );
        }
        self.named()
            .map_or_else(|| found(DEFAULT, "default".to_owned()), Ok)
    }

    pub(super) fn version_in_file(&self) -> Option<f64> {
        self.named().map(|target| target.version)
    }

    fn named(&self) -> Option<TargetRuby> {
        for (name, pattern) in version_files() {
            let text = self
                .find_file(name)
                .filter(|path| Path::new(path).is_file());
            let version = text
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|text| first_version(pattern, &String::from_utf8_lossy(&text)));
            if let Some(version) = version {
                let source = format!("`{name}`");
                return Some(TargetRuby { version, source });
            }
        }
        let path = lockfile_path(self.base_dir)?;
        let text = std::fs::read(&path).ok()?;
        let version = lockfile_version(&String::from_utf8_lossy(&text))?;
        let source = format!("`{path}`");
        Some(TargetRuby { version, source })
    }

    fn find_file(&self, name: &str) -> Option<String> {
        find_upwards(name, self.base_dir, None).next()
    }

    fn gemspec(&self) -> Option<String> {
        for dir in parents(self.base_dir) {
            let candidates: Vec<String> = names(dir)
                .into_iter()
                .filter(|name| name.ends_with(".gemspec") && !name.starts_with('.'))
                .collect();
            if let [name] = candidates.as_slice() {
                return Some(join(dir, name));
            }
            if Some(dir) == self.project_root {
                return None;
            }
        }
        None
    }
}

impl TargetRuby {
    pub(super) fn check(&self) -> Result<(), ConfigError> {
        if KNOWN.contains(&self.version) {
            return Ok(());
        }
        let version = float_text(self.version);
        let known = KNOWN.map(float_text).join(", ");
        let start = if self.version == 1.9 {
            format!(
                "RuboCop found unsupported Ruby version {version} in {}. {version}-compatible \
                 analysis was dropped after version 0.41.",
                self.source
            )
        } else {
            format!(
                "RuboCop found unknown Ruby version {version} in {}.",
                self.source
            )
        };
        Err(ConfigError::Invalid(format!(
            "{start}\nSupported versions: {known}"
        )))
    }
}

pub(super) fn smart_path(path: &str, cwd: &str) -> String {
    if path.starts_with(cwd) {
        relative(path, cwd, cwd)
    } else {
        path.to_owned()
    }
}

pub(super) fn lockfile_path(base_dir: &str) -> Option<String> {
    ["Gemfile.lock", "gems.locked"]
        .iter()
        .find_map(|name| find_upwards(name, base_dir, None).next())
}

fn version_files() -> [(&'static str, &'static Regex); 3] {
    static RUBY: LazyLock<Regex> = LazyLock::new(|| re(r"\A(?:ruby-)?([0-9]+\.[0-9]+)"));
    static MISE: LazyLock<Regex> = LazyLock::new(|| re(r#"(?m)^ruby = ["']([0-9]+\.[0-9]+)"#));
    static TOOLS: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^(?:ruby )([0-9]+\.[0-9]+)"));
    [
        (".ruby-version", &RUBY),
        ("mise.toml", &MISE),
        (".tool-versions", &TOOLS),
    ]
}

fn first_version(pattern: &Regex, text: &str) -> Option<f64> {
    pattern.captures(text)?[1].parse().ok()
}

fn lockfile_version(text: &str) -> Option<f64> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*RUBY\s*VERSION\s*$"));
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| re(r"^\s*ruby\s+([0-9]+\.[0-9]+)[p.0-9]*\s*$"));
    text.lines()
        .skip_while(|line| !HEADER.is_match(line))
        .find_map(|line| first_version(&VERSION, line))
}

fn leading_float(text: &str) -> f64 {
    static PATTERN: LazyLock<Regex> =
        LazyLock::new(|| re(r"^\s*([-+]?[0-9][0-9_]*(?:\.[0-9][0-9_]*)?(?:[eE][-+]?[0-9]+)?)"));
    PATTERN
        .captures(text)
        .and_then(|captures| captures[1].replace('_', "").parse().ok())
        .unwrap_or(0.0)
}

fn gemspec_version(path: &str) -> Result<Option<f64>, ConfigError> {
    let Some(text) = std::fs::read(path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
    else {
        return Ok(None);
    };
    if !text.contains("required_ruby_version") {
        return Ok(None);
    }
    let source = crate::source::Source::new(path, text);
    let parsed = crate::parse::parse(&source, 27);
    if !parsed.is_valid() {
        return Ok(None);
    }
    let Some(value) = parsed.tree.root().and_then(required_ruby_version) else {
        return Ok(None);
    };
    let Some(parts) = version_parts(value) else {
        return Ok(None);
    };
    let requirement = Requirement::parse(&parts).ok_or_else(|| {
        ConfigError::Invalid(format!("Illformed requirement {parts:?} in {path}"))
    })?;
    Ok(KNOWN.into_iter().find(|version| {
        GemVersion::parse(&format!("{}.99", float_text(*version)))
            .is_some_and(|version| requirement.satisfied_by(&version))
    }))
}

fn required_ruby_version(root: Node<'_>) -> Option<Node<'_>> {
    root.each_node()
        .find(|node| {
            node.is(Kind::Send)
                && node.child_count() == 3
                && node.sym(1) == Some("required_ruby_version=")
        })?
        .node(2)
}

fn version_parts(value: Node<'_>) -> Option<Vec<String>> {
    if value.is(Kind::Array) && value.children().all(is_string) {
        return value.children().map(string).collect();
    }
    if value.is(Kind::Str) {
        return Some(vec![string(Child::Node(value))?]);
    }
    let class = value
        .node(0)
        .filter(|_| value.is(Kind::Send) && value.sym(1) == Some("new"))?;
    let scope = class
        .node(0)
        .filter(|_| class.is(Kind::Const) && class.sym(1) == Some("Requirement"))?;
    if !(scope.is(Kind::Const) && scope.sym(1) == Some("Gem")) {
        return None;
    }
    let mut arguments: Vec<Child<'_>> = value.children().skip(2).collect();
    if let [Child::Node(array)] = arguments.as_slice()
        && array.is(Kind::Array)
    {
        arguments = array.children().collect();
    }
    if arguments.is_empty() {
        return None;
    }
    if arguments.iter().all(|argument| is_string(*argument)) {
        return arguments.into_iter().map(string).collect();
    }
    arguments
        .into_iter()
        .map(|argument| {
            let call = argument.node().filter(|node| {
                node.is(Kind::Send) && node.child_count() == 2 && node.sym(1) == Some("freeze")
            })?;
            string(call.child(0))
        })
        .collect()
}

fn is_string(child: Child<'_>) -> bool {
    child.node().is_some_and(|node| node.is(Kind::Str))
}

fn string(child: Child<'_>) -> Option<String> {
    let node = child.node().filter(|node| node.is(Kind::Str))?;
    node.child(0).str().map(ToOwned::to_owned)
}
