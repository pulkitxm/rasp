use crate::config::{CopConfig, Value};

#[must_use]
pub fn allowed_methods(config: &CopConfig) -> Vec<String> {
    let deprecated = ["IgnoredMethods", "ExcludedMethods"].map(|key| config.get(key));
    let has_regexp = deprecated
        .iter()
        .flatten()
        .filter_map(|value| value.as_array())
        .flatten()
        .any(|item| item.as_regexp().is_some());
    config
        .get("AllowedMethods")
        .into_iter()
        .chain(deprecated.into_iter().flatten().filter(|_| !has_regexp))
        .flat_map(Value::strings)
        .collect()
}

#[must_use]
pub fn is_allowed_method(config: &CopConfig, name: &str) -> bool {
    allowed_methods(config)
        .iter()
        .any(|allowed| allowed == name)
}
