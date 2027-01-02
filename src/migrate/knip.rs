use std::path::Path;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde_json::{Map, Value as Json};
use toml::Value;

use super::own::{Move, Proof};
use super::{Files, Removal, Source};
use crate::deadcode::js::config::{CONFIG_FILES, KNIP_ALONE, read_value, strings};
use crate::deadcode::js::parse::lines_left_unread;
use crate::deadcode::js::{depcheck, plugin_names};
use crate::deadcode::report::Kind;
use crate::deadcode::settings::ExportKind;

const PROOF: Proof = Proof::Run {
    args: &["deadcode", "--reporter", "json", "--no-exit-code"],
    row: |row| {
        if is_about_the_config(row) {
            return None;
        }
        let places = PLACES.as_ref().filter(|_| row.contains("package.json\""));
        Some(places.map_or_else(
            || row.to_owned(),
            |places| places.replace_all(row, "").into_owned(),
        ))
    },
};
const TARGET: &str = "[deadcode] in rasp.toml";

static PLACES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#","(?:line|col|pos)":\d+"#).ok());

const LISTS: [(&str, &str); 8] = [
    ("entry", "entry"),
    ("project", "project"),
    ("ignore", "ignore"),
    ("ignoreFiles", "ignore_files"),
    ("ignoreDependencies", "ignore_dependencies"),
    ("ignoreBinaries", "ignore_binaries"),
    ("ignoreUnresolved", "ignore_unresolved"),
    ("ignoreMembers", "ignore_members"),
];
const NOT_TEXTS: &str = "it is not a text or a list of texts";
const PLUGIN_KEYS: [&str; 3] = ["config", "entry", "project"];

fn is_about_the_config(row: &str) -> bool {
    CONFIG_FILES
        .iter()
        .any(|name| row.contains(&format!("{{\"file\":\"{name}\"")))
}

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    let found = CONFIG_FILES
        .iter()
        .map(|name| files.path(name))
        .find(|path| path.is_file());
    if let Some(path) = found {
        let name = files.shown(&path);
        let mut source = Source::new(name, TARGET);
        let Some(Json::Object(settings)) = read_value(&path)?.0 else {
            source.lost(
                "the whole file",
                "it is not a plain object, so write its settings into [deadcode] by hand",
            );
            return Ok(vec![step(source, toml::Table::new())]);
        };
        for line in unread_lines(files, &path)? {
            source.lost(
                format!("line {line}"),
                "it is code that rasp does not run, so write what it gives into [deadcode] by hand",
            );
        }
        source.removal = Some(Removal::Files(vec![path]));
        return Ok(vec![from_knip(source, &settings)]);
    }
    let package = files
        .read(&files.path("package.json"))?
        .and_then(|text| serde_json::from_str::<Json>(&text).ok());
    if let Some(Json::Object(settings)) = package.as_ref().and_then(|package| package.get("knip")) {
        let mut source = Source::new("package.json#knip", TARGET);
        source.removal = Some(Removal::PackageKey("knip"));
        return Ok(vec![from_knip(source, settings)]);
    }
    Ok(from_depcheck(files).into_iter().collect())
}

fn unread_lines(files: &Files, path: &Path) -> Result<Vec<usize>> {
    let is_json = path
        .extension()
        .is_some_and(|extension| extension == "json" || extension == "jsonc");
    if is_json {
        return Ok(Vec::new());
    }
    let text = files.read(path)?.unwrap_or_default();
    Ok(lines_left_unread(path, &text))
}

const fn step(source: Source, table: toml::Table) -> Move {
    Move {
        source,
        path: &["deadcode"],
        beside: &[],
        native: None,
        table,
        proof: PROOF,
        is_draft: false,
    }
}

fn from_depcheck(files: &Files) -> Option<Move> {
    let name = depcheck::file_name(&files.top)?;
    let config = depcheck::load(&files.top)?;
    let in_package = name.contains("package.json");
    let mut source = Source::new(
        if in_package {
            "package.json#depcheck".to_owned()
        } else {
            name.clone()
        },
        TARGET,
    );
    source.removal = Some(if in_package {
        Removal::PackageKey("depcheck")
    } else {
        Removal::Files(vec![files.path(&name)])
    });
    let mut table = toml::Table::new();
    if !config.root.ignore_dependencies.is_empty() {
        source.imported("ignores");
        put(
            &mut table,
            "ignore_dependencies",
            list(config.root.ignore_dependencies),
        );
    }
    if !config.exclude.is_empty() {
        source.imported("skip-missing");
        put(&mut table, "exclude", list(config.exclude));
    }
    for note in config.unread {
        source.lost("a setting", note);
    }
    Some(step(source, table))
}

fn from_knip(mut source: Source, settings: &Map<String, Json>) -> Move {
    let mut table = scope(settings, "", &mut source);
    for (written, own) in [("include", "include"), ("exclude", "exclude")] {
        let kinds = kinds(settings.get(written), written, &mut source);
        if !kinds.is_empty() {
            source.imported(written);
            put(&mut table, own, list(kinds));
        }
    }
    let ignored = strings(settings.get("ignoreWorkspaces")).unwrap_or_default();
    if !ignored.is_empty() {
        source.imported("ignoreWorkspaces");
        put(&mut table, "ignore_workspaces", list(ignored));
    }
    let mut rules = toml::Table::new();
    for (kind, level) in fields(settings.get("rules")) {
        let Some(kind) = known_kind(kind, "rules", &mut source) else {
            continue;
        };
        if let Some(level) = level.as_str() {
            source.imported(format!("rules.{kind}"));
            put(&mut rules, &kind, Value::String(level.to_owned()));
        } else {
            source.lost(format!("rules.{kind}"), "it is not error, warn or off");
        }
    }
    put_table(&mut table, "rules", rules);
    let mut workspaces = toml::Table::new();
    for (pattern, workspace) in fields(settings.get("workspaces")) {
        let Some(workspace) = workspace.as_object() else {
            source.lost(format!("workspaces.\"{pattern}\""), "it is not an object");
            continue;
        };
        if pattern == "." {
            let own = scope(workspace, "workspaces.\".\".", &mut source);
            join(&mut table, own);
            continue;
        }
        let place = format!("workspaces.\"{pattern}\".");
        let own = scope(workspace, &place, &mut source);
        put(&mut workspaces, pattern, Value::Table(own));
    }
    put_table(&mut table, "workspaces", workspaces);
    step(source, table)
}

fn join(base: &mut toml::Table, own: toml::Table) {
    for (key, value) in own {
        match (base.get_mut(&key), value) {
            (Some(Value::Array(known)), Value::Array(more))
                if !matches!(key.as_str(), "entry" | "project") =>
            {
                known.extend(more);
            }
            (Some(Value::Table(known)), Value::Table(more)) => known.extend(more),
            (_, value) => put(base, &key, value),
        }
    }
}

fn scope(settings: &Map<String, Json>, place: &str, source: &mut Source) -> toml::Table {
    let mut table = toml::Table::new();
    let plugins = plugin_names();
    let mut plugin_settings = toml::Table::new();
    for (key, value) in settings {
        if let Some((_, own)) = LISTS.iter().find(|(written, _)| written == key) {
            if !is_texts(value) {
                source.lost(format!("{place}{key}"), NOT_TEXTS);
                continue;
            }
            source.imported(format!("{place}{key}"));
            put(
                &mut table,
                own,
                list(strings(Some(value)).unwrap_or_default()),
            );
            continue;
        }
        match key.as_str() {
            "$schema" | "workspaces" => {}
            "include" | "exclude" | "rules" | "ignoreWorkspaces" if place.is_empty() => {}
            "includeEntryExports" => {
                if let Some(value) = value.as_bool() {
                    source.imported(format!("{place}{key}"));
                    put(&mut table, "include_entry_exports", Value::Boolean(value));
                } else {
                    source.lost(format!("{place}{key}"), "it is not true or false");
                }
            }
            "ignoreExportsUsedInFile" => {
                source.imported(format!("{place}{key}"));
                let kinds = used_in_file(value, &format!("{place}{key}"), source);
                put(&mut table, "ignore_used_in_file", kinds);
            }
            "ignoreIssues" if place == "workspaces.\".\"." => {
                source.dropped(format!("{place}{key}"), "knip does not read it there");
            }
            "ignoreIssues" => {
                let mut issues = toml::Table::new();
                for (file, ignored) in fields(Some(value)) {
                    let known = kinds(Some(ignored), key, source);
                    let is_whole = strings(Some(ignored)).is_none_or(|all| all.is_empty());
                    if is_whole || !known.is_empty() {
                        put(&mut issues, file, list(known));
                    }
                }
                source.imported(format!("{place}{key}"));
                put_table(&mut table, "ignore_issues", issues);
            }
            "paths" => {
                let mut paths = toml::Table::new();
                for (alias, targets) in fields(Some(value)) {
                    if !is_texts(targets) {
                        source.lost(format!("{place}{key}.\"{alias}\""), NOT_TEXTS);
                        continue;
                    }
                    let targets = strings(Some(targets)).unwrap_or_default();
                    put(&mut paths, alias, list(targets));
                }
                source.imported(format!("{place}{key}"));
                put_table(&mut table, "paths", paths);
            }
            name if plugins.contains(&name) => {
                if let Some(value) = plugin(value, &format!("{place}{key}"), source) {
                    source.imported(format!("{place}{key}"));
                    put(&mut plugin_settings, name, value);
                } else {
                    source.lost(
                        format!("{place}{key}"),
                        "it is not true, false, a list of files or an object",
                    );
                }
            }
            _ => source.lost(format!("{place}{key}"), "rasp has no setting for it"),
        }
    }
    put_table(&mut table, "plugins", plugin_settings);
    table
}

fn is_texts(value: &Json) -> bool {
    match value {
        Json::String(_) => true,
        Json::Array(items) => items.iter().all(Json::is_string),
        _ => false,
    }
}

fn used_in_file(value: &Json, place: &str, source: &mut Source) -> Value {
    let Json::Object(kinds) = value else {
        return Value::Boolean(value.as_bool() == Some(true));
    };
    let known = ExportKind::ALL.map(ExportKind::label);
    let mut counted = Vec::new();
    for (kind, counts) in kinds {
        match counts.as_bool() {
            Some(false) => {}
            Some(true) if known.contains(&kind.as_str()) => counted.push(kind.clone()),
            _ => source.lost(
                format!("{place}.{kind}"),
                "rasp has no such kind of export, or it is not true or false",
            ),
        }
    }
    list(counted)
}

fn plugin(value: &Json, place: &str, source: &mut Source) -> Option<Value> {
    Some(match value {
        Json::Bool(on) => Value::Boolean(*on),
        value if is_texts(value) => list(strings(Some(value))?),
        Json::Object(fields) => {
            let mut table = toml::Table::new();
            for (key, files) in fields {
                let is_known = PLUGIN_KEYS.contains(&key.as_str());
                match strings(Some(files)).filter(|_| is_known && is_texts(files)) {
                    Some(files) => put(&mut table, key, list(files)),
                    None => source.lost(
                        format!("{place}.{key}"),
                        "rasp reads config, entry and project of a plugin, each a list of files",
                    ),
                }
            }
            Value::Table(table)
        }
        _ => return None,
    })
}

fn known_kind(kind: &str, place: &str, source: &mut Source) -> Option<String> {
    if Kind::from_key(kind).is_some() {
        return Some(kind.to_owned());
    }
    let what = format!("{place}.{kind}");
    if KNIP_ALONE.contains(&kind) {
        source.dropped(what, "rasp does not report it");
    } else {
        source.dropped(what, "knip has no such issue type either");
    }
    None
}

fn kinds(value: Option<&Json>, place: &str, source: &mut Source) -> Vec<String> {
    strings(value)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|kind| known_kind(&kind, place, source))
        .collect()
}

fn fields(value: Option<&Json>) -> impl Iterator<Item = (&String, &Json)> {
    value.and_then(Json::as_object).into_iter().flatten()
}

fn list(items: Vec<String>) -> Value {
    Value::Array(items.into_iter().map(Value::String).collect())
}

fn put(table: &mut toml::Table, key: &str, value: Value) {
    drop(table.insert(key.to_owned(), value));
}

fn put_table(table: &mut toml::Table, key: &str, value: toml::Table) {
    if !value.is_empty() {
        put(table, key, Value::Table(value));
    }
}
