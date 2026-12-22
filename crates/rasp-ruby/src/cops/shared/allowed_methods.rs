use crate::config::{CopConfig, Value};

#[must_use]
pub fn is_allowed_method(config: &CopConfig, name: &str) -> bool {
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
        .any(|allowed| allowed == name)
}
