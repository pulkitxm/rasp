use std::path::Path;

use anyhow::{Context as _, Result};
use serde_yaml_ng::Value as Yaml;

pub(super) fn parse(text: &str, shown: &str) -> Result<Yaml> {
    let text = text
        .strip_prefix("spec:")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, rest)| rest);
    let mut value: Yaml = serde_yaml_ng::from_str(text)
        .with_context(|| format!("{shown} is not valid YAML; nothing was written"))?;
    value.apply_merge().with_context(|| {
        format!("{shown} has a merge key rasp cannot read; nothing was written")
    })?;
    Ok(value)
}

pub(super) fn read(root: &Path, file: &str) -> Result<Option<String>> {
    let path = root.join(file);
    if !path.is_file() {
        return Ok(None);
    }
    crate::engine::read_text(&path)
        .map(|text| Some(text.replace("\r\n", "\n")))
        .with_context(|| format!("cannot read {file}"))
}

pub(super) fn scalar(value: &Yaml) -> Option<String> {
    match value {
        Yaml::String(text) => Some(text.clone()),
        Yaml::Number(number) => Some(number.to_string()),
        Yaml::Bool(flag) => Some(flag.to_string()),
        Yaml::Null => Some(String::new()),
        Yaml::Tagged(tagged) => scalar(&tagged.value),
        Yaml::Sequence(_) | Yaml::Mapping(_) => None,
    }
}

pub(super) fn text(value: &Yaml, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(scalar)
        .filter(|text| !text.is_empty())
}

pub(super) fn strings(value: Option<&Yaml>) -> Vec<String> {
    match value {
        Some(Yaml::Sequence(items)) => items.iter().filter_map(scalar).collect(),
        Some(other) => scalar(other)
            .filter(|text| !text.is_empty())
            .into_iter()
            .collect(),
        None => Vec::new(),
    }
}

pub(super) fn entries(value: Option<&Yaml>) -> Vec<(String, &Yaml)> {
    value
        .and_then(Yaml::as_mapping)
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| Some((scalar(key)?, value)))
        .collect()
}
