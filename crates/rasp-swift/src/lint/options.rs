use serde_yaml_ng::{Mapping, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

impl Severity {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "warning" => Some(Self::Warning),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Levels {
    pub warning: usize,
    pub error: Option<usize>,
}

impl Levels {
    pub fn severity_above(self, value: usize) -> Option<(Severity, usize)> {
        match self.error {
            Some(error) if value > error => Some((Severity::Error, error)),
            _ if value > self.warning => Some((Severity::Warning, self.warning)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    value: Value,
}

impl Options {
    pub const fn new(value: Value) -> Self {
        Self { value }
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    fn mapping(&self) -> Option<&Mapping> {
        self.value.as_mapping()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.mapping()?.get(key)
    }

    pub fn severity(&self, default: Severity) -> Severity {
        self.value
            .as_str()
            .or_else(|| self.get("severity")?.as_str())
            .and_then(Severity::from_name)
            .unwrap_or(default)
    }

    pub fn severity_of(&self, key: &str) -> Option<Severity> {
        self.get(key)?.as_str().and_then(Severity::from_name)
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        match self.get(key) {
            Some(Value::Bool(value)) => *value,
            Some(Value::String(text)) => match text.to_lowercase().as_str() {
                "yes" | "on" => true,
                "no" | "off" => false,
                _ => default,
            },
            _ => default,
        }
    }

    pub fn usize(&self, key: &str) -> Option<usize> {
        self.get(key).and_then(as_usize)
    }

    pub fn string(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn strings(&self, key: &str) -> Option<Vec<String>> {
        strings(self.get(key)?)
    }

    pub fn nested(&self, key: &str) -> Self {
        Self::new(self.get(key).cloned().unwrap_or_default())
    }

    pub fn levels(&self, warning: usize, error: Option<usize>) -> Levels {
        if let Some(warning) = as_usize(&self.value) {
            return Levels {
                warning,
                error: None,
            };
        }
        if let Some(list) = self.value.as_sequence() {
            let mut levels = list.iter().filter_map(as_usize);
            return Levels {
                warning: levels.next().unwrap_or(warning),
                error: levels.next(),
            };
        }
        if self.get("warning").is_none() && self.get("error").is_none() {
            return Levels { warning, error };
        }
        Levels {
            warning: self.usize("warning").unwrap_or(warning),
            error: self.usize("error"),
        }
    }
}

fn as_usize(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

pub fn strings(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Sequence(list) => list.iter().map(text).collect(),
        value => Some(vec![text(value)?]),
    }
}

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}
