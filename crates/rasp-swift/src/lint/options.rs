use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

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

#[derive(Clone, Debug, Default)]
pub struct Options {
    value: Value,
    reads: Option<Arc<Mutex<Reads>>>,
}

#[derive(Debug, Default)]
pub struct Reads {
    pub known: BTreeSet<String>,
    pub invalid: BTreeSet<String>,
}

impl Options {
    pub const fn new(value: Value) -> Self {
        Self { value, reads: None }
    }

    pub fn recorded(value: Value) -> (Self, Arc<Mutex<Reads>>) {
        let reads = Arc::default();
        let options = Self {
            value,
            reads: Some(Arc::clone(&reads)),
        };
        (options, reads)
    }

    fn read<'v, T>(&'v self, key: &str, read: impl FnOnce(&'v Value) -> Option<T>) -> Option<T> {
        let value = self.get(key)?;
        let found = read(value);
        if let (None, Some(reads)) = (&found, &self.reads) {
            let mut reads = reads.lock().unwrap_or_else(PoisonError::into_inner);
            _ = reads.invalid.insert(key.to_owned());
        }
        found
    }

    pub fn value(&self) -> &Value {
        &self.value
    }

    fn mapping(&self) -> Option<&Mapping> {
        self.value.as_mapping()
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        if let Some(reads) = &self.reads {
            let mut reads = reads.lock().unwrap_or_else(PoisonError::into_inner);
            _ = reads.known.insert(key.to_owned());
        }
        self.mapping()?.get(key)
    }

    pub fn severity(&self, default: Severity) -> Severity {
        self.value
            .as_str()
            .and_then(Severity::from_name)
            .or_else(|| self.severity_of("severity"))
            .unwrap_or(default)
    }

    pub fn severity_of(&self, key: &str) -> Option<Severity> {
        self.read(key, |value| Severity::from_name(value.as_str()?))
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        let read = |value: &Value| match value {
            Value::Bool(value) => Some(*value),
            Value::String(text) => match text.to_lowercase().as_str() {
                "yes" | "on" => Some(true),
                "no" | "off" => Some(false),
                _ => None,
            },
            _ => None,
        };
        self.read(key, read).unwrap_or(default)
    }

    pub fn usize(&self, key: &str) -> Option<usize> {
        self.read(key, as_usize)
    }

    pub fn string(&self, key: &str) -> Option<&str> {
        self.read(key, Value::as_str)
    }

    pub fn strings(&self, key: &str) -> Option<Vec<String>> {
        self.read(key, only_strings)
    }

    pub fn texts(&self, key: &str) -> Option<Vec<String>> {
        self.read(key, strings)
    }

    pub fn texts_if_valid(&self, key: &str) -> Option<Vec<String>> {
        self.get(key).and_then(only_strings)
    }

    pub fn numbers(&self, key: &str) -> Option<Vec<f64>> {
        self.read(key, |value| {
            let single = std::slice::from_ref(value);
            let numbers = value.as_sequence().map_or(single, Vec::as_slice);
            numbers.iter().map(Value::as_f64).collect()
        })
    }

    pub fn names(&self, key: &str, known: &[&str]) -> Option<Vec<String>> {
        self.read(key, |value| {
            only_strings(value)
                .filter(|names| names.iter().all(|name| known.contains(&name.as_str())))
        })
    }

    pub fn choice(&self, key: &str, known: &[&str]) -> Option<&str> {
        self.read(key, |value| {
            value.as_str().filter(|name| known.contains(name))
        })
    }

    pub fn word<T>(&self, key: &str, read: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        self.get(key)?.as_str()?;
        self.read(key, |value| read(value.as_str()?))
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }

    pub fn reject(&self, key: &str) {
        _ = self.read(key, |_| None::<()>);
    }

    pub fn nested(&self, key: &str) -> Self {
        Self {
            value: self.get(key).cloned().unwrap_or_default(),
            reads: self.reads.clone(),
        }
    }

    pub fn levels_of(&self, key: &str, warning: usize) -> Levels {
        self.check_levels(key);
        self.nested(key).levels(warning, None)
    }

    pub fn check_levels(&self, key: &str) {
        let is_valid = self.get(key).is_none_or(|value| {
            let levels = value.as_sequence();
            value.is_mapping()
                || as_usize(value).is_some()
                || levels.is_some_and(|list| {
                    !list.is_empty() && list.iter().all(|level| as_usize(level).is_some())
                })
        });
        if !is_valid {
            self.reject(key);
        }
    }

    pub fn levels(&self, warning: usize, error: Option<usize>) -> Levels {
        if let Some(warning) = as_usize(&self.value) {
            return Levels {
                warning,
                error: None,
            };
        }
        if let Some(list) = self.value.as_sequence() {
            let levels: Option<Vec<_>> = list.iter().map(as_usize).collect();
            return match levels.as_deref() {
                Some([warning, others @ ..]) => Levels {
                    warning: *warning,
                    error: others.first().copied(),
                },
                _ => Levels { warning, error },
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

fn only_strings(value: &Value) -> Option<Vec<String>> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    match value {
        Value::Sequence(list) => list.iter().map(text).collect(),
        value => Some(vec![text(value)?]),
    }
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
