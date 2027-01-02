use anyhow::{Context as _, Result};
use serde_json::{Map, Value as Json};
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};

pub(super) const PATH: &[&str] = &["lint", "javascript"];
pub(super) const TARGET: &str = "[lint.javascript] in rasp.toml";
const JSON: [&str; 2] = [".oxlintrc.json", ".oxlintrc.jsonc"];
const CODE: [&str; 2] = ["oxlint.config.ts", "oxlint.config.mts"];

const OPTIONS: [(&str, &str); 4] = [
    ("typeAware", "type_aware"),
    ("typeCheck", "type_check"),
    ("denyWarnings", "deny_warnings"),
    (
        "respectEslintDisableDirectives",
        "respect_eslint_disable_directives",
    ),
];

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    if let Some(name) = CODE.iter().find(|name| files.has(name)) {
        let mut source = Source::new(*name, TARGET);
        source.lost(
            "the whole file",
            "it is code, so write its settings into [lint.javascript] by hand",
        );
        return Ok(vec![step(source, Table::new())]);
    }
    for name in JSON {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        let config = crate::deep_json::from_str::<Json>(&text)
            .with_context(|| format!("invalid JSON in {name}"))?;
        let mut source = Source::new(name, TARGET);
        source.removal = Some(Removal::Files(vec![path]));
        let empty = Map::new();
        let table = settings(config.as_object().unwrap_or(&empty), &mut source);
        return Ok(vec![step(source, table)]);
    }
    Ok(Vec::new())
}

const fn step(source: Source, table: Table) -> Move {
    Move {
        source,
        path: PATH,
        beside: &[],
        native: None,
        table,
        proof: Proof::Scripts,
        is_draft: false,
    }
}

fn settings(config: &Map<String, Json>, source: &mut Source) -> Table {
    let mut table = Table::new();
    let is_open = config.contains_key("extends") || holds_js_plugins(config);
    for (key, value) in config {
        match key.as_str() {
            "options" => {
                for (key, value) in value.as_object().into_iter().flatten() {
                    option(key, value, &mut table, source);
                }
            }
            "categories" => {
                let mut categories = Table::new();
                for (name, level) in value.as_object().into_iter().flatten() {
                    if let Some(level) = level_of(level) {
                        put(&mut categories, name, Value::String(level.to_owned()));
                    }
                }
                source.imported("categories");
                put(&mut table, "categories", Value::Table(categories));
            }
            "ignorePatterns" => {
                source.imported(key);
                put_toml(&mut table, "exclude", value, key, source);
            }
            "extends" => {
                source.imported(key);
                put_toml(&mut table, "extends", value, key, source);
            }
            "overrides" => {
                let overrides: Vec<Value> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Json::as_object)
                    .enumerate()
                    .map(|(at, item)| {
                        let place = format!("overrides[{at}].");
                        Value::Table(scope(item, &place, is_open, source))
                    })
                    .collect();
                put(&mut table, "overrides", Value::Array(overrides));
            }
            _ => {}
        }
    }
    table.extend(scope(config, "", is_open, source));
    table
}

fn holds_js_plugins(config: &Map<String, Json>) -> bool {
    let overrides = config.get("overrides").and_then(Json::as_array);
    config.contains_key("jsPlugins")
        || overrides
            .into_iter()
            .flatten()
            .any(|item| item.get("jsPlugins").is_some())
}

fn scope(config: &Map<String, Json>, place: &str, is_open: bool, source: &mut Source) -> Table {
    let mut table = Table::new();
    for (key, value) in config {
        let named = format!("{place}{key}");
        match key.as_str() {
            "files" if !place.is_empty() => {
                put_toml(&mut table, "files", &listed(value), &named, source);
            }
            "excludeFiles" if !place.is_empty() => {
                put_toml(&mut table, "exclude_files", &listed(value), &named, source);
            }
            "plugins" | "env" => {
                source.imported(named.clone());
                put_toml(&mut table, key, value, &named, source);
            }
            "settings" if place.is_empty() => {
                source.imported(named.clone());
                put_toml(&mut table, key, value, &named, source);
            }
            "jsPlugins" => {
                source.imported(named.clone());
                put_toml(&mut table, "js_plugins", value, &named, source);
            }
            "globals" => {
                let mut globals = Table::new();
                for (name, value) in value.as_object().into_iter().flatten() {
                    let value = match value {
                        Json::Bool(true) => "writable",
                        Json::String(text) if text == "writeable" => "writable",
                        Json::String(text) if text == "writable" || text == "off" => text,
                        _ => "readonly",
                    };
                    put(&mut globals, name, Value::String(value.to_owned()));
                }
                source.imported(named);
                put(&mut table, "globals", Value::Table(globals));
            }
            "rules" => {
                let mut rules = Table::new();
                for (name, setting) in value.as_object().into_iter().flatten() {
                    rule(name, setting, &named, is_open, &mut rules, source);
                }
                put(&mut table, "rules", Value::Table(rules));
            }
            _ if place.is_empty() => {
                if !matches!(
                    key.as_str(),
                    "$schema"
                        | "options"
                        | "categories"
                        | "ignorePatterns"
                        | "extends"
                        | "overrides"
                ) {
                    source.lost(named, "rasp has no setting for it");
                }
            }
            _ => source.lost(named, "rasp has no setting for it"),
        }
    }
    table
}

fn listed(value: &Json) -> Json {
    match value {
        Json::String(_) => Json::Array(vec![value.clone()]),
        value => value.clone(),
    }
}

fn option(key: &str, value: &Json, table: &mut Table, source: &mut Source) {
    let named = format!("options.{key}");
    if let Some((_, own)) = OPTIONS.iter().find(|(written, _)| *written == key) {
        source.imported(named.clone());
        put_toml(table, own, value, &named, source);
    } else if key == "maxWarnings" {
        source.imported(named.clone());
        put_toml(table, "max_warnings", value, &named, source);
    } else if key == "reportUnusedDisableDirectives" {
        if let Some(level) = level_of(value) {
            source.imported(named);
            put(
                table,
                "report_unused_disable_directives",
                Value::String(level.to_owned()),
            );
        }
    } else {
        source.lost(named, "rasp has no setting for it");
    }
}

fn level_of(value: &Json) -> Option<&'static str> {
    match value {
        Json::String(text) => match text.as_str() {
            "allow" | "off" => Some("off"),
            "warn" => Some("warn"),
            "deny" | "error" => Some("error"),
            _ => None,
        },
        Json::Number(number) => match number.as_u64() {
            Some(0) => Some("off"),
            Some(1) => Some("warn"),
            Some(2) => Some("error"),
            _ => None,
        },
        _ => None,
    }
}

fn rule(
    name: &str,
    setting: &Json,
    place: &str,
    is_open: bool,
    rules: &mut Table,
    source: &mut Source,
) {
    let (level, options) = match setting {
        Json::Array(items) => match items.split_first() {
            Some((level, options)) => (level_of(level), options),
            None => (None, &[][..]),
        },
        level => (level_of(level), &[][..]),
    };
    let named = format!("{place}.{name}");
    let Some(level) = level else {
        source.lost(named, format!("{setting} is not a level"));
        return;
    };
    if !is_open && crate::oxlint::rule(name).is_none() {
        if level == "off" {
            source.dropped(named, "there is no such rule, and it is off");
        } else {
            source.lost(named, "there is no such rule");
        }
        return;
    }
    let level = Value::String(level.to_owned());
    let options: Option<Vec<Value>> = options.iter().map(to_toml).collect();
    let Some(options) = options else {
        source.lost(named, "TOML cannot say `null`, which its options hold");
        return;
    };
    let value = match options.as_slice() {
        [] => level,
        [Value::Table(only)] if !only.contains_key("level") && !only.contains_key("options") => {
            let mut table = Table::from_iter([("level".to_owned(), level)]);
            table.extend(only.clone());
            Value::Table(table)
        }
        _ => Value::Table(Table::from_iter([
            ("level".to_owned(), level),
            ("options".to_owned(), Value::Array(options)),
        ])),
    };
    source.imported(named);
    put(rules, name, value);
}

pub(super) fn to_toml(value: &Json) -> Option<Value> {
    Some(match value {
        Json::Null => return None,
        Json::Bool(value) => Value::Boolean(*value),
        Json::Number(number) => match number.as_i64() {
            Some(whole) => Value::Integer(whole),
            None => Value::Float(number.as_f64()?),
        },
        Json::String(text) => Value::String(text.clone()),
        Json::Array(items) => Value::Array(items.iter().map(to_toml).collect::<Option<_>>()?),
        Json::Object(fields) => Value::Table(
            fields
                .iter()
                .map(|(key, value)| Some((key.clone(), to_toml(value)?)))
                .collect::<Option<_>>()?,
        ),
    })
}

fn put_toml(table: &mut Table, key: &str, value: &Json, named: &str, source: &mut Source) {
    match to_toml(value) {
        Some(value) => put(table, key, value),
        None => source.lost(named, "TOML cannot say `null`, which it holds"),
    }
}

pub(super) fn put(table: &mut Table, key: &str, value: Value) {
    let is_empty = match &value {
        Value::Table(fields) => fields.is_empty(),
        Value::Array(items) => items.is_empty() && key != "plugins",
        _ => false,
    };
    if !is_empty {
        drop(table.insert(key.to_owned(), value));
    }
}
