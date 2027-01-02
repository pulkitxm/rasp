use anyhow::{Context as _, Result};
use serde_json::{Value as Json, json};
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};

const FILES: [&str; 3] = [".yamllint", ".yamllint.yaml", ".yamllint.yml"];
const NO_SETTING: &str = "rasp has no setting for it";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Empty,
    Default,
    Relaxed,
}

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    for name in FILES {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        let mut source = Source::new(name, "[lint.yaml] in rasp.toml");
        source.removal = Some(Removal::Files(vec![path]));
        return Ok(vec![Move {
            table: table(&text, &mut source).with_context(|| format!("invalid {name}"))?,
            source,
            path: &["lint", "yaml"],
            beside: &[],
            proof: Proof::Loads,
            native: None,
            is_draft: false,
        }]);
    }
    Ok(Vec::new())
}

fn table(text: &str, source: &mut Source) -> Result<Table> {
    let config: Json = serde_yaml_ng::from_str(text)?;
    let mut table = Table::new();
    let base = match config.get("extends").and_then(Json::as_str) {
        None => Base::Empty,
        Some("default") => Base::Default,
        Some("relaxed") => Base::Relaxed,
        Some(other) => {
            source.lost(format!("extends: {other}"), "rasp reads no other config");
            Base::Empty
        }
    };
    let mut rules = known(base);
    for (key, value) in config.as_object().into_iter().flatten() {
        match key.as_str() {
            "extends" if base != Base::Empty => source.imported("extends"),
            "extends" => {}
            "rules" => {
                for (rule, setting) in value.as_object().into_iter().flatten() {
                    change(&mut rules, rule, setting);
                }
            }
            "ignore" => {
                let (left_out, lost) = ignored(value);
                if !left_out.is_empty() {
                    source.imported("ignore");
                    drop(table.insert("exclude".to_owned(), Value::Array(left_out)));
                }
                for pattern in lost {
                    source.lost(format!("ignore: {pattern}"), NO_SETTING);
                }
            }
            "yaml-files" => source.lost(key, "rasp reads the files that end in .yml or .yaml"),
            _ => source.lost(key, NO_SETTING),
        }
    }
    let mut written = Table::new();
    for (rule, setting) in &rules {
        rule_table(rule, setting, &mut written, source);
    }
    if !written.is_empty() {
        drop(table.insert("rules".to_owned(), Value::Table(written)));
    }
    Ok(table)
}

fn known(base: Base) -> Vec<(String, Json)> {
    let (layout, hint) = match base {
        Base::Empty => return Vec::new(),
        Base::Default => ("error", "warning"),
        Base::Relaxed => ("warning", "disable"),
    };
    let inside = usize::from(base == Base::Relaxed);
    let brackets = json!({ "level": layout, "max-spaces-inside": inside });
    let sequences = if base == Base::Relaxed {
        json!("consistent")
    } else {
        json!(true)
    };
    let rules = [
        ("anchors", json!("enable")),
        ("braces", brackets.clone()),
        ("brackets", brackets),
        ("colons", json!({ "level": layout })),
        ("commas", json!({ "level": layout })),
        ("comments", json!({ "level": hint })),
        ("comments-indentation", json!({ "level": hint })),
        ("document-start", json!({ "level": hint })),
        ("empty-lines", json!({ "level": layout })),
        ("hyphens", json!({ "level": layout })),
        (
            "indentation",
            json!({ "level": layout, "indent-sequences": sequences }),
        ),
        ("key-duplicates", json!("enable")),
        (
            "line-length",
            json!({ "level": layout, "allow-non-breakable-inline-mappings": base == Base::Relaxed }),
        ),
        ("new-line-at-end-of-file", json!("enable")),
        ("new-lines", json!("enable")),
        ("trailing-spaces", json!("enable")),
        ("truthy", json!({ "level": hint })),
    ];
    rules
        .into_iter()
        .filter(|(_, setting)| setting.get("level") != Some(&json!("disable")))
        .map(|(rule, setting)| (rule.to_owned(), setting))
        .collect()
}

fn change(rules: &mut Vec<(String, Json)>, rule: &str, setting: &Json) {
    let place = rules.iter().position(|(known, _)| known == rule);
    let (Some(new), Some(old)) = (
        setting.as_object(),
        place.and_then(|place| rules.get_mut(place)),
    ) else {
        if let Some(place) = place {
            if is_on(setting) {
                return;
            }
            drop(rules.remove(place));
        }
        rules.push((rule.to_owned(), setting.clone()));
        return;
    };
    let mut all = old.1.as_object().cloned().unwrap_or_default();
    all.extend(new.clone());
    old.1 = Json::Object(all);
}

fn is_on(setting: &Json) -> bool {
    matches!(setting.as_str(), Some("enable")) || setting == &Json::Bool(true)
}

fn ignored(value: &Json) -> (Vec<Value>, Vec<String>) {
    let patterns: Vec<&str> = match value {
        Json::String(text) => text.lines().collect(),
        Json::Array(list) => list.iter().filter_map(Json::as_str).collect(),
        _ => Vec::new(),
    };
    let (lost, kept): (Vec<&str>, Vec<&str>) = patterns
        .into_iter()
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty() && !pattern.starts_with('#'))
        .partition(|pattern| pattern.starts_with('!'));
    (
        kept.into_iter().map(Value::from).collect(),
        lost.into_iter().map(str::to_owned).collect(),
    )
}

fn rule_table(rule: &str, setting: &Json, written: &mut Table, source: &mut Source) {
    let is_off = setting == &Json::Bool(false) || setting.as_str() == Some("disable");
    if is_off {
        if rule == "key-duplicates" {
            drop(written.insert("duplicate-keys".to_owned(), "off".into()));
        }
        source.imported(rule);
        return;
    }
    let options = setting.as_object().cloned().unwrap_or_default();
    let level = match options.get("level").and_then(Json::as_str) {
        Some("warning") => "warn",
        _ => "error",
    };
    let set = |option: &str| options.get(option) == Some(&Json::Bool(true));
    if rule == "anchors" {
        if set("forbid-duplicated-anchors") {
            drop(written.insert("duplicate-anchors".to_owned(), level.into()));
        }
        if set("forbid-unused-anchors") {
            drop(written.insert("unused-anchors".to_owned(), level.into()));
        }
        if options.get("forbid-undeclared-aliases") == Some(&Json::Bool(false)) {
            source.lost(
                "anchors.forbid-undeclared-aliases",
                "for rasp an alias without an anchor is always invalid YAML",
            );
        }
        source.imported(rule);
        return;
    }
    let mut table = Table::new();
    for (option, value) in &options {
        let (option, value) = match (rule, option.as_str()) {
            (_, "level") => continue,
            ("key-duplicates", "forbid-duplicated-merge-keys") => ("merge_keys".to_owned(), value),
            ("indentation", "check-multi-line-strings") if value == &Json::Bool(false) => continue,
            ("indentation", "check-multi-line-strings")
            | ("key-ordering", "ignored-keys")
            | (_, "ignore" | "ignore-from-file") => {
                source.lost(format!("{rule}.{option}"), NO_SETTING);
                continue;
            }
            _ => (option.replace('-', "_"), value),
        };
        if let Ok(value) = Value::try_from(value) {
            drop(table.insert(option, value));
        }
    }
    let name = match rule {
        "key-duplicates" => "duplicate-keys",
        other => other,
    };
    if !crate::tools::YAML_RULES.contains(&format!("yaml/{name}").as_str()) {
        source.lost(rule, NO_SETTING);
        return;
    }
    let value = if table.is_empty() {
        Value::from(level)
    } else {
        drop(table.insert("level".to_owned(), level.into()));
        Value::Table(table)
    };
    drop(written.insert(name.to_owned(), value));
    source.imported(rule);
}

#[cfg(test)]
pub(crate) fn rules_of(text: &str) -> Result<(Table, bool)> {
    let mut source = Source::new(FILES[0], "");
    let yaml = table(text, &mut source)?;
    let lint = Table::from_iter([("yaml".to_owned(), Value::Table(yaml))]);
    let whole = Table::from_iter([("lint".to_owned(), Value::Table(lint))]);
    Ok((whole, source.complete()))
}
