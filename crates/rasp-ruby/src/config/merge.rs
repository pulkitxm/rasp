use rustc_hash::FxHashSet;

use super::value::{Map, Value, union};

pub(super) fn merge(base: &Map, derived: &Map, mode: &Map, unset_nil: bool) -> Map {
    let mut result = base.clone();
    for (key, value) in derived {
        let Some(old) = base.get(key) else {
            result.insert(key.clone(), value.clone());
            continue;
        };
        if unset_nil && *value == Value::Nil {
            result.shift_remove(key);
            continue;
        }
        let merged = match (old, value) {
            (Value::Map(old), Value::Map(value)) => Value::Map(merge(old, value, mode, unset_nil)),
            _ if unites(derived, base, mode, key) => union(old, value),
            _ => value.clone(),
        };
        result.insert(key.clone(), merged);
    }
    result
}

fn unites(derived: &Map, base: &Map, root_mode: &Map, key: &str) -> bool {
    let is_array = |map: &Map| matches!(map.get(key), Some(Value::Array(_)));
    if !is_array(base) && !is_array(derived) {
        return false;
    }
    for map in [derived, base] {
        if let Some(mode) = map.get("inherit_mode").and_then(Value::as_map) {
            if names(mode, "override", key) {
                return false;
            }
            if names(mode, "merge", key) {
                return true;
            }
        }
    }
    names(root_mode, "merge", key)
}

fn names(mode: &Map, action: &str, key: &str) -> bool {
    mode.get(action).is_some_and(|keys| keys.includes(key))
}

pub(super) fn with_preview(mode: &Map, preview: bool) -> Map {
    let mut mode = mode.clone();
    let list = |action: &str| mode.get(action).map(Value::list).unwrap_or_default();
    let exclude = Value::Str("Exclude".to_owned());
    if preview && !list("override").contains(&exclude) && !list("merge").contains(&exclude) {
        let mut merged = list("merge");
        merged.push(exclude);
        mode.insert("merge".to_owned(), Value::Array(merged));
    }
    mode
}

pub(super) fn is_disabled(map: &Map, department: &str) -> bool {
    map.get(department)
        .and_then(|section| section.get("Enabled"))
        .is_some_and(Value::is_false)
}

pub(super) fn override_departments(base: &Map, derived: &mut Map) {
    let cops: Vec<String> = derived
        .keys()
        .filter(|key| {
            key.rfind('/')
                .is_some_and(|at| is_disabled(derived, &key[..at]) || is_disabled(base, &key[..at]))
        })
        .cloned()
        .collect();
    for cop in cops {
        if let Some(Value::Map(section)) = derived.get_mut(&cop)
            && let Some(enabled) = section.get_mut("Enabled")
            && enabled.truthy()
        {
            *enabled = Value::Str("override_department".to_owned());
        }
    }
}

pub(super) fn disable_departments(base: &Map, derived: &mut Map) {
    let departments: FxHashSet<&str> = base
        .keys()
        .filter_map(|key| key.rfind('/').map(|at| &key[..at]))
        .collect();
    let disabled: Vec<&str> = derived
        .keys()
        .map(String::as_str)
        .filter(|key| departments.contains(key) && is_disabled(derived, key))
        .filter_map(|key| departments.get(key).copied())
        .collect();
    for department in disabled {
        let cops = base.iter().filter(|(cop, section)| {
            cop.strip_prefix(department)
                .is_some_and(|rest| rest.starts_with('/'))
                && section.get("Enabled").is_some_and(Value::is_true)
        });
        for (cop, _) in cops {
            let off = Map::from_iter([("Enabled".to_owned(), Value::Bool(false))]);
            let section = match derived.shift_remove(cop) {
                None => Value::Map(off),
                Some(Value::Map(section)) => {
                    Value::Map(merge(&off, &section, &Map::default(), false))
                }
                Some(other) => other,
            };
            derived.shift_insert(0, cop.clone(), section);
        }
    }
}

pub(super) fn apply_preview(defaults: &Map, preview: bool) -> Map {
    let mut defaults = defaults.clone();
    for section in defaults.values_mut() {
        if let Value::Map(section) = section
            && let Some(Value::Map(overrides)) = section.get("Preview")
        {
            let overrides = overrides.clone();
            section.shift_remove("Preview");
            if preview {
                section.extend(overrides);
            }
        }
    }
    defaults
}

pub(super) fn set_enabled(map: &mut Map, enabled: bool) {
    for section in map.values_mut() {
        if let Value::Map(section) = section {
            section.insert("Enabled".to_owned(), Value::Bool(enabled));
        }
    }
}
