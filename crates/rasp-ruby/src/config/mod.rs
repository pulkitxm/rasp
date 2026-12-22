mod defaults;
mod value;
mod yaml;
use indexmap::IndexMap;
pub use value::{Map, Value};
#[derive(Debug, Default, Clone)]
pub struct CopConfig(Map);
impl CopConfig {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }
    pub fn int(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_int()
    }
    pub fn bool(&self, key: &str) -> Option<bool> {
        self.get(key)?.as_bool()
    }
    pub fn truthy(&self, key: &str) -> bool {
        self.get(key).is_some_and(Value::truthy)
    }
    pub fn strings(&self, key: &str) -> Vec<String> {
        self.get(key).map(Value::strings).unwrap_or_default()
    }
}
#[derive(Debug, Default)]
pub struct Config {
    cops: IndexMap<String, CopConfig>,
    empty: CopConfig,
}
impl Config {
    pub fn with(text: &str) -> Self {
        let mut cops: IndexMap<String, CopConfig> = defaults::DEFAULTS
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), CopConfig(v.as_map()?.clone()))))
            .collect();
        if let Ok(doc) = yaml::parse(text)
            && let Some(map) = doc.value.as_map()
        {
            for (cop, value) in map {
                for (key, value) in value.as_map().into_iter().flatten() {
                    cops.entry(cop.clone())
                        .or_default()
                        .0
                        .insert(key.clone(), value.clone());
                }
            }
        }
        Self {
            cops,
            empty: CopConfig::default(),
        }
    }
    pub fn for_cop(&self, name: &str) -> &CopConfig {
        self.cops.get(name).unwrap_or(&self.empty)
    }
    pub fn for_enabled_cop(&self, name: &str) -> &CopConfig {
        if self.cop_enabled(name) {
            self.for_cop(name)
        } else {
            &self.empty
        }
    }
    pub fn cop_relevant_file(&self, _name: &str, _path: &str) -> bool {
        true
    }
    pub fn cop_enabled(&self, name: &str) -> bool {
        self.for_cop(name).bool("Enabled") == Some(true)
    }
    pub fn target_ruby_version(&self) -> u16 {
        self.for_cop("AllCops")
            .get("TargetRubyVersion")
            .and_then(Value::as_float)
            .map_or(27, |v| (v * 10.0).round() as u16)
    }
}
#[derive(Debug)]
pub enum ConfigError {
    Syntax(String),
    Unsupported(String),
}
