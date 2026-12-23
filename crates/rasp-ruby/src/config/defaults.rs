use std::sync::LazyLock;

use super::value::Map;
use super::{Value, yaml};

pub(super) static DEFAULTS: LazyLock<Map> = LazyLock::new(|| embedded(include_str!("default.yml")));

pub(super) static OBSOLETION: LazyLock<Map> =
    LazyLock::new(|| embedded(include_str!("obsoletion.yml")));

pub(super) static PLUGIN_OBSOLETION: LazyLock<Map> =
    LazyLock::new(|| embedded(include_str!("plugin_obsoletion.yml")));

pub(super) static PLUGINS: LazyLock<Map> = LazyLock::new(|| embedded(include_str!("plugins.yml")));

fn embedded(text: &str) -> Map {
    match yaml::parse(text) {
        Ok(yaml::Document {
            value: Value::Map(map),
            ..
        }) => map,
        _ => Map::new(),
    }
}
