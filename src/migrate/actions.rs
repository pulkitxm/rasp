use anyhow::{Context as _, Result};
use serde_json::Value as Json;
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};

const PROOF: Proof = Proof::Run {
    args: &["lint", ".github/workflows", "--format", "json"],
    row: |row| {
        row.contains("\"rule\":\"actionlint/").then(|| {
            row.replace(
                "under [lint.actions] in rasp.toml",
                "in actionlint.yaml config file",
            )
            .replace("in actionlint.yaml config file", "in actionlint.yaml")
        })
    },
};

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    for name in [".github/actionlint.yaml", ".github/actionlint.yml"] {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        let config: Json = crate::merged_yaml::from_str(&text)
            .with_context(|| format!("invalid YAML in {name}"))?;
        let mut source = Source::new(name, "[lint.actions] in rasp.toml");
        source.removal = Some(Removal::Files(vec![path]));
        return Ok(vec![Move {
            table: table(&config, &mut source),
            source,
            path: &["lint", "actions"],
            beside: &[],
            native: None,
            proof: PROOF,
            is_draft: false,
        }]);
    }
    Ok(Vec::new())
}

fn table(config: &Json, source: &mut Source) -> Table {
    let mut table = Table::new();
    for (key, value) in config.as_object().into_iter().flatten() {
        match key.as_str() {
            "self-hosted-runner" => {
                for (key, value) in value.as_object().into_iter().flatten() {
                    let named = format!("self-hosted-runner.{key}");
                    if key == "labels" {
                        put(&mut table, "runner_labels", strings(value, named, source));
                    } else {
                        source.lost(named, "rasp has no setting for it");
                    }
                }
            }
            "config-variables" => {
                let names = strings(value, key.clone(), source);
                if value.is_array() {
                    drop(table.insert("config_variables".to_owned(), names));
                }
            }
            "paths" => {
                let mut ignore = Table::new();
                for (glob, options) in value.as_object().into_iter().flatten() {
                    for (key, value) in options.as_object().into_iter().flatten() {
                        let named = format!("paths.\"{glob}\".{key}");
                        if key == "ignore" {
                            put(&mut ignore, glob, strings(value, named, source));
                        } else {
                            source.lost(named, "rasp has no setting for it");
                        }
                    }
                }
                if !ignore.is_empty() {
                    drop(table.insert("ignore".to_owned(), Value::Table(ignore)));
                }
            }
            _ => source.lost(key, "rasp has no setting for it"),
        }
    }
    table
}

fn strings(value: &Json, named: String, source: &mut Source) -> Value {
    if value.is_array() || value.is_null() {
        source.imported(named);
    } else {
        source.lost(named, "actionlint reads a list here");
    }
    let one = |item: &Json| {
        Value::String(
            item.as_str()
                .map_or_else(|| item.to_string(), str::to_owned),
        )
    };
    Value::Array(value.as_array().into_iter().flatten().map(one).collect())
}

fn put(table: &mut Table, key: &str, value: Value) {
    if value.as_array().is_some_and(|items| !items.is_empty()) {
        drop(table.insert(key.to_owned(), value));
    }
}
