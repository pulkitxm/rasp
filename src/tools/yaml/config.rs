use std::collections::BTreeMap;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

use crate::config::{Config, globs};
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct YamlLint {
    #[serde(default, deserialize_with = "globs")]
    pub(crate) exclude: Vec<String>,
    #[serde(default)]
    pub(crate) rules: Rules,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Setting<T> {
    level: Option<Severity>,
    pub(super) options: T,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct NoOptions;

impl<'de> Deserialize<'de> for NoOptions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let table = toml::Table::deserialize(deserializer)?;
        table.keys().next().map_or(Ok(Self), |key| {
            Err(D::Error::custom(format!(
                "unknown field `{key}`, this rule only takes a `level`"
            )))
        })
    }
}

impl JsonSchema for NoOptions {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "NoOptions".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "object", "additionalProperties": false })
    }
}

impl<'de, T: Default + DeserializeOwned> Deserialize<'de> for Setting<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut table = match toml::Value::deserialize(deserializer)? {
            toml::Value::Table(table) => table,
            level => {
                return Ok(Self {
                    level: Some(level.try_into().map_err(D::Error::custom)?),
                    options: T::default(),
                });
            }
        };
        let level = table.remove("level").map(toml::Value::try_into);
        Ok(Self {
            level: Some(
                level
                    .transpose()
                    .map_err(D::Error::custom)?
                    .unwrap_or(Severity::Error),
            ),
            options: table.try_into().map_err(D::Error::custom)?,
        })
    }
}

impl<T: JsonSchema> JsonSchema for Setting<T> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("YamlRule{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let level = generator.subschema_for::<Severity>();
        let mut table = T::json_schema(generator);
        let properties = table
            .ensure_object()
            .entry("properties")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(properties) = properties.as_object_mut() {
            drop(properties.insert("level".to_owned(), level.clone().to_value()));
        }
        json_schema!({ "anyOf": [level, table] })
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DuplicateKeys {
    pub(super) merge_keys: bool,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct UnknownTags {
    pub(super) allow: Vec<String>,
}

macro_rules! rules {
    ($($field:ident: $options:ty = $id:literal, $default:ident;)*) => {
        #[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
        #[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
        pub(crate) struct Rules {
            $(pub(super) $field: Setting<$options>,)*
        }

        pub(crate) const IDS: &[&str] = &[$($id,)*];

        impl Rules {
            fn levels(&self) -> Vec<(&'static str, Option<Severity>, Severity)> {
                vec![$(($id, self.$field.level, Severity::$default),)*]
            }
        }
    };
}

rules! {
    syntax: NoOptions = "yaml/syntax", Error;
    duplicate_keys: DuplicateKeys = "yaml/duplicate-keys", Error;
    no_anchors: NoOptions = "yaml/no-anchors", Off;
    no_aliases: NoOptions = "yaml/no-aliases", Off;
    one_document: NoOptions = "yaml/one-document", Off;
    unknown_tags: UnknownTags = "yaml/unknown-tags", Off;
    unknown_directives: NoOptions = "yaml/unknown-directives", Off;
}

pub(crate) struct Chosen<'a> {
    pub(super) rules: &'a Rules,
    levels: BTreeMap<&'static str, Severity>,
}

impl<'a> Chosen<'a> {
    pub(crate) fn new(config: &'a Config) -> Self {
        let rules = &config.lint.yaml.rules;
        let level = |(id, set, default): (&'static str, Option<Severity>, Severity)| {
            let named = super::super::named(config, id).then_some(Severity::Error);
            let set = set.filter(|level| *level != Severity::Off || named.is_none());
            let level = set.or(named).unwrap_or(default);
            (level != Severity::Off).then_some((id, level))
        };
        Self {
            rules,
            levels: rules.levels().into_iter().filter_map(level).collect(),
        }
    }

    pub(super) fn level(&self, id: &str) -> Option<Severity> {
        self.levels.get(id).copied()
    }

    pub(crate) fn identity(&self) -> String {
        format!("{:?} {:?}", self.rules, self.levels)
    }
}

pub(crate) fn is_off_unless_named(config: &Config, id: &str) -> bool {
    let levels = config.lint.yaml.rules.levels();
    levels
        .into_iter()
        .any(|(known, set, default)| known == id && set.unwrap_or(default) == Severity::Off)
}
