use std::path::Path;

use anyhow::{Context as _, Result};
use serde::de::{
    Deserialize, Deserializer, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use serde_yaml_ng::value::{Tag, TaggedValue};
use serde_yaml_ng::{Mapping, Value as Yaml};

struct Psych(Yaml);

struct ReadsAsPsych;

fn merge(into: &mut Mapping, value: Yaml) {
    match value {
        Yaml::Mapping(other) => {
            for (key, value) in other {
                drop(into.insert(key, value));
            }
        }
        Yaml::Sequence(others) => {
            for other in others.into_iter().rev() {
                merge(into, other);
            }
        }
        _ => {}
    }
}

impl<'de> Visitor<'de> for ReadsAsPsych {
    type Value = Psych;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("any YAML value")
    }

    fn visit_bool<E>(self, flag: bool) -> Result<Psych, E> {
        Ok(Psych(flag.into()))
    }

    fn visit_i64<E>(self, number: i64) -> Result<Psych, E> {
        Ok(Psych(number.into()))
    }

    fn visit_u64<E>(self, number: u64) -> Result<Psych, E> {
        Ok(Psych(number.into()))
    }

    fn visit_f64<E>(self, number: f64) -> Result<Psych, E> {
        Ok(Psych(number.into()))
    }

    fn visit_str<E>(self, text: &str) -> Result<Psych, E> {
        Ok(Psych(text.into()))
    }

    fn visit_unit<E>(self) -> Result<Psych, E> {
        Ok(Psych(Yaml::Null))
    }

    fn visit_none<E>(self) -> Result<Psych, E> {
        Ok(Psych(Yaml::Null))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Psych, A::Error> {
        let mut all = Vec::new();
        while let Some(Psych(item)) = items.next_element()? {
            all.push(item);
        }
        Ok(Psych(Yaml::Sequence(all)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Psych, A::Error> {
        let mut all = Mapping::new();
        while let Some((Psych(key), Psych(value))) = entries.next_entry()? {
            if key == "<<" {
                merge(&mut all, value);
            } else {
                drop(all.insert(key, value));
            }
        }
        Ok(Psych(Yaml::Mapping(all)))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, tagged: A) -> Result<Psych, A::Error> {
        let (tag, contents) = tagged.variant::<String>()?;
        let Psych(value) = contents.newtype_variant()?;
        Ok(Psych(Yaml::Tagged(Box::new(TaggedValue {
            tag: Tag::new(tag),
            value,
        }))))
    }
}

impl<'de> Deserialize<'de> for Psych {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(ReadsAsPsych)
    }
}

fn without_a_header(text: &str) -> &str {
    text.strip_prefix("spec:")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, rest)| rest)
}

pub(super) fn parse_as_gitlab(text: &str, shown: &str) -> Result<Yaml> {
    let Psych(value) = serde_yaml_ng::from_str(without_a_header(text))
        .with_context(|| format!("{shown} is not valid YAML; nothing was written"))?;
    Ok(value)
}

pub(super) fn parse(text: &str, shown: &str) -> Result<Yaml> {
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

pub(super) fn steps(value: Option<&Yaml>) -> Vec<&Yaml> {
    let listed = value.and_then(Yaml::as_sequence).into_iter().flatten();
    listed
        .flat_map(|step| match step.get("parallel") {
            Some(inner @ Yaml::Sequence(_)) if step.get("if").is_none() => steps(Some(inner)),
            _ => vec![step],
        })
        .collect()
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
