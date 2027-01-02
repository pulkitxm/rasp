use std::sync::{LazyLock, OnceLock};

use rustc_hash::FxHashMap;

use super::value::Map;
use super::{Value, yaml};

pub(super) static DEFAULTS: LazyLock<Map> = LazyLock::new(|| embedded(include_str!("default.yml")));

pub(super) static OBSOLETION: LazyLock<Map> =
    LazyLock::new(|| embedded(include_str!("obsoletion.yml")));

pub(super) static PLUGIN_OBSOLETION: LazyLock<Map> =
    LazyLock::new(|| embedded(include_str!("plugin_obsoletion.yml")));

static PLUGINS: LazyLock<FxHashMap<&str, Plugin>> =
    LazyLock::new(|| sections(include_str!("plugins.yml")).collect());

struct Plugin {
    text: &'static str,
    settings: OnceLock<Option<Value>>,
}

fn sections(text: &'static str) -> impl Iterator<Item = (&'static str, Plugin)> {
    let is_heading = |line: &str| line.starts_with(|first: char| first.is_ascii_alphabetic());
    let mut starts = Vec::new();
    let mut place = 0;
    for line in text.split_inclusive('\n') {
        if is_heading(line) {
            starts.push(place);
        }
        place += line.len();
    }
    let ends: Vec<_> = starts.iter().copied().skip(1).chain([place]).collect();
    starts.into_iter().zip(ends).map(|(start, end)| {
        let text = &text[start..end];
        let name = text.split(':').next().unwrap_or_default();
        let settings = OnceLock::new();
        (name, Plugin { text, settings })
    })
}

pub(super) fn plugin(name: &str) -> Option<&'static Value> {
    let plugin = PLUGINS.get(name)?;
    let read = || embedded(plugin.text).get(name).cloned();
    plugin.settings.get_or_init(read).as_ref()
}

fn embedded(text: &str) -> Map {
    match yaml::parse(text) {
        Ok(yaml::Document {
            value: Value::Map(map),
            ..
        }) => map,
        _ => Map::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, embedded, plugin};

    #[test]
    fn the_settings_of_one_plugin_are_those_of_the_whole_file() {
        let all = embedded(include_str!("plugins.yml"));
        assert!(all.len() > 15);
        for (name, settings) in &all {
            assert_eq!(plugin(name), Some(settings), "{name}");
        }
        assert_eq!(plugin("rubocop-unknown"), None::<&Value>);
    }
}
