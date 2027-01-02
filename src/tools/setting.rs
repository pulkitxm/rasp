use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};

use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default)]
pub(crate) struct Setting<T> {
    pub(super) level: Option<Severity>,
    pub(super) options: T,
}

#[derive(Debug, Clone, Default)]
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
    fn schema_name() -> Cow<'static, str> {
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
    fn schema_name() -> Cow<'static, str> {
        format!("Rule{}", T::schema_name()).into()
    }

    fn schema_id() -> Cow<'static, str> {
        format!("{}::Setting<{}>", module_path!(), T::schema_id()).into()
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
