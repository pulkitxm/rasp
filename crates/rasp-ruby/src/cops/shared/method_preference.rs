use std::collections::HashMap;

use crate::cop::Cx;

#[must_use]
pub fn preferred_methods(cx: &Cx<'_>, defaults: &[&str]) -> HashMap<String, String> {
    let pairs: Vec<_> = cx
        .config
        .map("PreferredMethods")
        .into_iter()
        .flatten()
        .filter(|(_, value)| value.truthy())
        .map(|(key, value)| (key.clone(), value.to_string()))
        .collect();
    let is_override = |name: &String| {
        !defaults.contains(&name.as_str()) && pairs.iter().any(|(_, preferred)| preferred == name)
    };
    pairs
        .iter()
        .filter(|(name, _)| !is_override(name))
        .cloned()
        .collect()
}
