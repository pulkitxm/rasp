/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use serde_yaml_ng::{Mapping, Value};

const MAX_FLOW_DEPTH: usize = 1000;

pub(super) struct Table<'v> {
    name: &'v str,
    entries: Option<&'v Mapping>,
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some(String::new()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Number(value) => Some(value.to_string()),
        Value::String(value) => Some(value.clone()),
        Value::Sequence(_) | Value::Mapping(_) | Value::Tagged(_) => None,
    }
}

fn is_unset(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(value) => !value,
        Value::String(text) => text.is_empty(),
        Value::Sequence(items) => items.is_empty(),
        Value::Mapping(entries) => entries.is_empty(),
        Value::Number(_) | Value::Tagged(_) => false,
    }
}

impl<'v> Table<'v> {
    pub(super) fn new(name: &'v str, value: &'v Value) -> Result<Self, String> {
        let entries = match value {
            Value::Null => None,
            Value::Mapping(entries) => Some(entries),
            _ => return Err(format!("yaml: {name}: expected a mapping")),
        };
        Ok(Self { name, entries })
    }

    pub(super) fn only(self, known: &[&str]) -> Result<Self, String> {
        for key in self.entries.into_iter().flat_map(Mapping::keys) {
            let key = scalar(key).unwrap_or_default();
            if !known.contains(&key.as_str()) {
                let name = self.name;
                return Err(format!("yaml: {name}: field {key} not found"));
            }
        }
        Ok(self)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries
            .is_none_or(|entries| entries.values().all(is_unset))
    }

    pub(super) fn get(&self, key: &str) -> &'v Value {
        self.entries
            .and_then(|entries| entries.get(key))
            .unwrap_or(&Value::Null)
    }

    pub(super) fn table(&self, key: &'v str) -> Result<Self, String> {
        Self::new(key, self.get(key))
    }

    pub(super) fn text(&self, key: &str) -> Result<String, String> {
        scalar(self.get(key)).ok_or_else(|| format!("{}: {key} must be a string", self.name))
    }

    pub(super) fn flag(&self, key: &str) -> Result<bool, String> {
        match self.get(key) {
            Value::Null => Ok(false),
            Value::Bool(value) => Ok(*value),
            Value::String(text) if matches!(text.as_str(), "yes" | "Yes" | "on" | "y") => Ok(true),
            Value::String(text) if matches!(text.as_str(), "no" | "No" | "off" | "n") => Ok(false),
            _ => Err(format!("{}: {key} must be true or false", self.name)),
        }
    }

    pub(super) fn items(&self, key: &str) -> Result<&'v [Value], String> {
        match self.get(key) {
            Value::Null => Ok(&[]),
            Value::Sequence(items) => Ok(items),
            _ => Err(format!("{}: {key} must be a list", self.name)),
        }
    }

    pub(super) fn list(&self, key: &str) -> Result<Vec<String>, String> {
        strings(self.name, key, self.get(key))
    }

    pub(super) fn lists(&self, key: &'v str) -> Result<Vec<(String, Vec<String>)>, String> {
        let table = self.table(key)?;
        table
            .entries
            .into_iter()
            .flatten()
            .map(|(name, value)| {
                let name = scalar(name).unwrap_or_default();
                let list = strings(key, &name, value)?;
                Ok((name, list))
            })
            .collect()
    }
}

fn strings(owner: &str, key: &str, value: &Value) -> Result<Vec<String>, String> {
    let error = || format!("{owner}: {key} must be a list of strings");
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Sequence(items) => items
            .iter()
            .map(|item| scalar(item).ok_or_else(error))
            .collect(),
        _ => Err(error()),
    }
}

fn too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    text.bytes().any(|byte| {
        match byte {
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > MAX_FLOW_DEPTH
    })
}

pub(super) fn parse(text: &str) -> Result<Value, String> {
    if too_deep(text) {
        return Err("the configuration is nested too deeply".to_owned());
    }
    let mut value: Value = serde_yaml_ng::from_str(text).map_err(|error| error.to_string())?;
    value.apply_merge().map_err(|error| error.to_string())?;
    Ok(value)
}
