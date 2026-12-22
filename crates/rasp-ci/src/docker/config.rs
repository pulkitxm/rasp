use crate::Severity;
use libyaml_safer::{Document, Node, NodeData, Parser};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelType {
    Text,
    Url,
    Semver,
    Hash,
    Rfc3339,
    Spdx,
    Email,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub ignored: Vec<String>,
    pub error: Vec<String>,
    pub warning: Vec<String>,
    pub info: Vec<String>,
    pub style: Vec<String>,
    pub trusted_registries: Vec<String>,
    pub label_schema: Vec<(String, LabelType)>,
    pub strict_labels: bool,
    pub disable_ignore_pragma: bool,
    pub no_fail: bool,
    pub failure_threshold: Option<Threshold>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Threshold {
    Severity(Severity),
    Never,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environment {
    pub ignore: Option<String>,
    pub override_error: Option<String>,
    pub override_warning: Option<String>,
    pub override_info: Option<String>,
    pub override_style: Option<String>,
    pub trusted_registries: Option<String>,
    pub require_labels: Option<String>,
    pub strict_labels: Option<String>,
    pub disable_ignore_pragma: Option<String>,
    pub no_fail: Option<String>,
    pub failure_threshold: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locations {
    pub config_home: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

impl LabelType {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "text" | "" => Ok(Self::Text),
            "url" => Ok(Self::Url),
            "semver" => Ok(Self::Semver),
            "hash" => Ok(Self::Hash),
            "rfc3339" => Ok(Self::Rfc3339),
            "spdx" => Ok(Self::Spdx),
            "email" => Ok(Self::Email),
            _ => Err(format!("unknown label type {name:?}")),
        }
    }
}

impl Threshold {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "error" => Ok(Self::Severity(Severity::Error)),
            "warning" => Ok(Self::Severity(Severity::Warning)),
            "info" => Ok(Self::Severity(Severity::Info)),
            "style" | "ignore" => Ok(Self::Severity(Severity::Style)),
            "none" => Ok(Self::Never),
            _ => Err(format!("unknown failure threshold {name:?}")),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut bytes = text.as_bytes();
        let mut parser = Parser::new();
        parser.set_input_string(&mut bytes);
        let document = Document::load(&mut parser).map_err(|error| error.to_string())?;
        let mut config = Self::default();
        if let Some(root) = document.nodes.first() {
            let reader = Reader {
                document: &document,
            };
            for (key, value) in reader.mapping(root, "the configuration")? {
                config.set(&reader, key, value)?;
            }
        }
        let next = Document::load(&mut parser).map_err(|error| error.to_string())?;
        if next.nodes.is_empty() {
            Ok(config)
        } else {
            Err(String::from("the file holds more than one YAML document"))
        }
    }

    #[must_use]
    pub fn find(root: &Path, locations: &Locations) -> Option<PathBuf> {
        let mut candidates = vec![root.join(".hadolint")];
        candidates.extend(
            locations
                .config_home
                .iter()
                .map(|folder| folder.join("hadolint")),
        );
        if let Some(home) = &locations.home {
            candidates.push(home.join(".config/hadolint"));
            candidates.push(home.join(".hadolint/hadolint"));
            candidates.push(home.join("hadolint/config"));
            candidates.push(home.join(".hadolint"));
        }
        candidates
            .into_iter()
            .flat_map(|base| ["yaml", "yml"].map(|extension| with_suffix(&base, extension)))
            .find(|path| path.is_file())
    }

    #[must_use]
    pub fn with_environment(mut self, environment: &Environment) -> Self {
        extend(&mut self.ignored, environment.ignore.as_deref());
        extend(&mut self.error, environment.override_error.as_deref());
        extend(&mut self.warning, environment.override_warning.as_deref());
        extend(&mut self.info, environment.override_info.as_deref());
        extend(&mut self.style, environment.override_style.as_deref());
        extend(
            &mut self.trusted_registries,
            environment.trusted_registries.as_deref(),
        );
        if let Some(labels) = environment
            .require_labels
            .as_deref()
            .and_then(required_labels)
        {
            self.label_schema
                .retain(|(name, _)| labels.iter().all(|(replaced, _)| replaced != name));
            self.label_schema.extend(labels);
        }
        self.strict_labels |= truthy(environment.strict_labels.as_deref());
        self.disable_ignore_pragma |= truthy(environment.disable_ignore_pragma.as_deref());
        self.no_fail |= truthy(environment.no_fail.as_deref());
        if let Some(Ok(threshold)) = environment
            .failure_threshold
            .as_deref()
            .map(Threshold::parse)
        {
            self.failure_threshold = Some(threshold);
        }
        self
    }

    fn set(&mut self, reader: &Reader<'_>, key: &Node, value: &Node) -> Result<(), String> {
        let Some(key) = Reader::string(key) else {
            return Ok(());
        };
        if Reader::is_null(value) {
            return Ok(());
        }
        match key {
            "ignored" => self.ignored = reader.strings(value, key)?,
            "trustedRegistries" => self.trusted_registries = reader.strings(value, key)?,
            "strict-labels" => self.strict_labels = Reader::boolean(value, key)?,
            "disable-ignore-pragma" => self.disable_ignore_pragma = Reader::boolean(value, key)?,
            "no-fail" => self.no_fail = Reader::boolean(value, key)?,
            "no-color" => drop(Reader::boolean(value, key)?),
            "failure-threshold" => {
                self.failure_threshold =
                    Some(Threshold::parse(Reader::required_string(value, key)?)?);
            }
            "format" => check_format(Reader::required_string(value, key)?)?,
            "override" => self.set_overrides(reader, value)?,
            "label-schema" => {
                for (name, kind) in reader.mapping(value, key)? {
                    let name = Reader::required_string(name, key)?;
                    let kind = LabelType::parse(Reader::required_string(kind, key)?)?;
                    self.label_schema.push((String::from(name), kind));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn set_overrides(&mut self, reader: &Reader<'_>, value: &Node) -> Result<(), String> {
        for (level, rules) in reader.mapping(value, "override")? {
            let Some(level) = Reader::string(level).filter(|_| !Reader::is_null(rules)) else {
                continue;
            };
            let target = match level {
                "error" => &mut self.error,
                "warning" => &mut self.warning,
                "info" => &mut self.info,
                "style" => &mut self.style,
                _ => continue,
            };
            *target = reader.strings(rules, level)?;
        }
        Ok(())
    }

    pub(super) fn severity_override(&self, rule: &str) -> Option<Severity> {
        [
            (&self.error, Severity::Error),
            (&self.warning, Severity::Warning),
            (&self.info, Severity::Info),
            (&self.style, Severity::Style),
        ]
        .into_iter()
        .find(|(rules, _)| rules.iter().any(|name| name == rule))
        .map(|(_, severity)| severity)
    }
}

fn with_suffix(base: &Path, extension: &str) -> PathBuf {
    let mut path = base.as_os_str().to_os_string();
    path.push(".");
    path.push(extension);
    PathBuf::from(path)
}

fn extend(target: &mut Vec<String>, list: Option<&str>) {
    if let Some(list) = list {
        target.extend(list.split(',').map(String::from));
    }
}

fn required_labels(list: &str) -> Option<Vec<(String, LabelType)>> {
    list.split(',')
        .map(|item| {
            let (name, kind) = item.split_once(':').unwrap_or((item, ""));
            LabelType::parse(kind)
                .ok()
                .map(|kind| (String::from(name), kind))
        })
        .collect()
}

fn truthy(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "y" | "on"
        )
    })
}

fn check_format(name: &str) -> Result<(), String> {
    const FORMATS: [&str; 10] = [
        "tty",
        "json",
        "checkstyle",
        "codeclimate",
        "gitlab_codeclimate",
        "gnu",
        "codacy",
        "sonarqube",
        "sarif",
        "junit",
    ];
    if FORMATS.contains(&name) {
        Ok(())
    } else {
        Err(format!("unknown output format {name:?}"))
    }
}

struct Reader<'d> {
    document: &'d Document,
}

impl<'d> Reader<'d> {
    fn node(&self, id: i32) -> Option<&'d Node> {
        let index = usize::try_from(id).ok()?.checked_sub(1)?;
        self.document.nodes.get(index)
    }

    fn mapping(&self, node: &'d Node, what: &str) -> Result<Vec<(&'d Node, &'d Node)>, String> {
        if Self::is_null(node) {
            return Ok(Vec::new());
        }
        let NodeData::Mapping { pairs, .. } = &node.data else {
            return Err(format!("{what} has to be a mapping"));
        };
        let entries: Vec<_> = pairs
            .iter()
            .filter_map(|pair| Some((self.node(pair.key)?, self.node(pair.value)?)))
            .collect();
        for (index, (key, _)) in entries.iter().enumerate() {
            if let Some(name) = Self::string(key)
                && entries
                    .iter()
                    .take(index)
                    .any(|(earlier, _)| Self::string(earlier) == Some(name))
            {
                return Err(format!("the key {name:?} is set twice"));
            }
        }
        Ok(entries)
    }

    const fn scalar(node: &'d Node) -> Option<(&'d str, bool)> {
        match &node.data {
            NodeData::Scalar { value, style } => {
                let plain = !matches!(
                    style,
                    libyaml_safer::ScalarStyle::SingleQuoted
                        | libyaml_safer::ScalarStyle::DoubleQuoted
                        | libyaml_safer::ScalarStyle::Literal
                        | libyaml_safer::ScalarStyle::Folded
                );
                Some((value.as_str(), plain))
            }
            _ => None,
        }
    }

    fn is_null(node: &'d Node) -> bool {
        matches!(Self::scalar(node), Some((value, true)) if matches!(value, "" | "~" | "null" | "Null" | "NULL"))
    }

    fn string(node: &'d Node) -> Option<&'d str> {
        let (value, plain) = Self::scalar(node)?;
        let other =
            plain && (Self::is_null(node) || is_boolean(value) || value.parse::<f64>().is_ok());
        (!other).then_some(value)
    }

    fn required_string(node: &'d Node, what: &str) -> Result<&'d str, String> {
        Self::string(node).ok_or_else(|| format!("{what} has to be text"))
    }

    fn strings(&self, node: &'d Node, what: &str) -> Result<Vec<String>, String> {
        let NodeData::Sequence { items, .. } = &node.data else {
            return Err(format!("{what} has to be a list"));
        };
        items
            .iter()
            .filter_map(|&item| self.node(item))
            .map(|item| Self::required_string(item, what).map(String::from))
            .collect()
    }

    fn boolean(node: &'d Node, what: &str) -> Result<bool, String> {
        match Self::scalar(node) {
            Some((value, true)) if is_boolean(value) => Ok(value.eq_ignore_ascii_case("true")),
            _ => Err(format!("{what} has to be true or false")),
        }
    }
}

fn is_boolean(value: &str) -> bool {
    matches!(
        value,
        "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
    )
}
