use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result};
use serde_json::Value as Json;
use toml::{Table, Value};
use toml_edit::{ArrayOfTables, DocumentMut, Item, TableLike};

use super::Source;
use super::oxlint::put;
use crate::rules::by_language::LANGUAGES;

const EVERYWHERE: &str = "**/*";

pub(super) fn language_of(id: &str) -> Option<&'static str> {
    LANGUAGES
        .iter()
        .find(|language| language.rules.iter().any(|(own, _)| *own == id))
        .map(|language| language.name)
}

pub(super) fn setting(level: &str, options: Option<Value>) -> Value {
    let level = Value::String(level.to_owned());
    let Some(Value::Table(options)) = options.filter(|_| level.as_str() != Some("off")) else {
        return level;
    };
    let mut table = Table::new();
    put(&mut table, "level", level.clone());
    for (key, value) in options {
        put(&mut table, &snake_case(&key), value);
    }
    if table.len() == 1 {
        return level;
    }
    Value::Table(table)
}

fn snake_case(key: &str) -> String {
    let mut name = String::with_capacity(key.len() + 2);
    for letter in key.chars() {
        if letter.is_ascii_uppercase() {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

#[derive(Debug, Default)]
pub(super) struct Natives {
    rules: Table,
    overrides: Vec<Value>,
}

impl Natives {
    pub(super) fn everywhere(&mut self, files: &[String], mut rules: Table) {
        rules.retain(|_, level| level.as_str() != Some("off"));
        if files.is_empty() {
            self.rules = rules;
        } else {
            self.only(files, rules);
        }
    }

    pub(super) fn nowhere(&mut self, exclude: &[String]) {
        let below = self
            .overrides
            .iter()
            .filter_map(|one| one.get("rules")?.as_table());
        let ids = below.chain([&self.rules]).flat_map(Table::keys);
        let off: Table = ids.map(|id| (id.clone(), "off".into())).collect();
        if !exclude.is_empty() {
            self.only(exclude, off);
        }
    }

    pub(super) fn beside(
        &mut self,
        files: &[String],
        exclude: &[String],
        rules: Table,
        everywhere: &Table,
    ) {
        let before = |id: &String| everywhere.get(id).cloned().unwrap_or_else(|| "off".into());
        let back: Table = rules.keys().map(|id| (id.clone(), before(id))).collect();
        if files.is_empty() {
            self.only(&[EVERYWHERE.to_owned()], rules);
        } else {
            self.only(files, rules);
        }
        if !exclude.is_empty() {
            self.only(exclude, back);
        }
    }

    fn only(&mut self, files: &[String], rules: Table) {
        if rules.is_empty() {
            return;
        }
        let files = files.iter().map(|glob| Value::String(glob.clone()));
        let mut table = Table::new();
        put(&mut table, "files", Value::Array(files.collect()));
        put(&mut table, "rules", Value::Table(rules));
        self.overrides.push(Value::Table(table));
    }

    pub(super) fn table(self) -> Table {
        let mut table = Table::new();
        put(&mut table, "rules", Value::Table(self.rules));
        put(&mut table, "overrides", Value::Array(self.overrides));
        table
    }
}

fn forget_places(table: &mut dyn TableLike) {
    for (_, item) in table.iter_mut() {
        if let Item::Table(below) = item {
            below.set_position(None);
            forget_places(below);
        }
    }
}

pub(super) fn merged(text: &str, native: &Table, source: &mut Source) -> Result<String> {
    let known: Table = text.parse()?;
    let mut doc: DocumentMut = text.parse()?;
    let more: DocumentMut = toml::to_string_pretty(native)?.parse()?;
    let own = known.get("rules").and_then(Value::as_table);
    let rules = native.get("rules").and_then(Value::as_table);
    for (id, value) in rules.into_iter().flatten() {
        match own.and_then(|own| own.get(id)) {
            Some(own) if own == value => {}
            Some(_) => source.lost(id.clone(), "[rules] already sets it to something else"),
            None => {
                let place = doc
                    .entry("rules")
                    .or_insert_with(|| Item::Table(toml_edit::Table::new()));
                let item = more.get("rules").and_then(|rules| rules.get(id));
                if let (Some(place), Some(item)) = (place.as_table_like_mut(), item) {
                    drop(place.insert(id, item.clone()));
                    forget_places(place);
                }
            }
        }
    }
    let own = known.get("overrides").and_then(Value::as_array);
    let overrides = native.get("overrides").and_then(Value::as_array);
    let written = more.get("overrides").and_then(Item::as_array_of_tables);
    let written = written.into_iter().flatten();
    for (value, table) in overrides.into_iter().flatten().zip(written) {
        if own.is_some_and(|own| own.contains(value)) {
            continue;
        }
        let mut table = table.clone();
        table.set_position(None);
        forget_places(&mut table);
        let place = doc
            .entry("overrides")
            .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
        if let Some(tables) = place.as_array_of_tables_mut() {
            tables.push(table);
        } else if let Some(list) = place.as_array_mut() {
            list.push(table.into_inline_table());
        }
    }
    Ok(doc.to_string())
}

pub(super) fn found(top: &Path) -> Result<Vec<(String, String)>> {
    let output = Command::new(std::env::current_exe()?)
        .args(["check", "--format", "json"])
        .current_dir(top)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .context("cannot start rasp again")?;
    let report: Json =
        serde_json::from_slice(&output.stdout).context("cannot read the report of rasp check")?;
    let found = report.get("diagnostics").and_then(Json::as_array);
    Ok(found
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let rule = item.get("rule")?.as_str()?;
            let path = item.get("path")?.as_str()?;
            language_of(rule).map(|_| (path.to_owned(), rule.to_owned()))
        })
        .collect())
}
