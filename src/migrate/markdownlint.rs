use std::path::PathBuf;

use anyhow::{Context as _, Result};
use serde_json::{Map, Value as Json};
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};
use crate::tools::markdown::{REPORT_WHAT_FMT_WRITES, RULES, has_option};

const RULE_FILES: [&str; 5] = [
    ".markdownlint.jsonc",
    ".markdownlint.json",
    ".markdownlint.yaml",
    ".markdownlint.yml",
    ".markdownlintrc",
];
const RUN_FILES: [&str; 2] = [".markdownlint-cli2.jsonc", ".markdownlint-cli2.yaml"];
const IGNORE_FILE: &str = ".markdownlintignore";
const NO_SETTING: &str = "rasp has no setting for it";

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    let (mut names, mut paths) = (Vec::new(), Vec::new());
    let mut source = Source::new("", "[lint.markdown] in rasp.toml");
    let mut settings = None;
    let mut exclude = Vec::new();
    if let Some((name, path, config)) = first(files, &RULE_FILES)? {
        names.push(name);
        paths.push(path);
        settings = Some(config);
    }
    if let Some((name, path, config)) = first(files, &RUN_FILES)? {
        names.push(name);
        paths.push(path);
        let own = run_settings(config, &mut exclude, &mut source);
        match (&settings, own) {
            (Some(_), Some(_)) => source.lost(
                format!("config of {name}"),
                "the other file also sets the rules, so merge the two by hand",
            ),
            (None, own) => settings = Some(own.unwrap_or_default()),
            _ => {}
        }
    }
    let ignore = files.path(IGNORE_FILE);
    if let Some(text) = files.read(&ignore)? {
        names.push(IGNORE_FILE);
        paths.push(ignore);
        let lines = text.lines().map(str::trim);
        for pattern in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
            leave_out(pattern, &mut exclude, &mut source);
        }
    }
    if names.is_empty() {
        return Ok(Vec::new());
    }
    source.name = names.join(" and ");
    source.removal = Some(Removal::Files(paths));
    let mut table = rules(settings.unwrap_or_default(), &mut source);
    if !exclude.is_empty() {
        source.imported(crate::style::plural(exclude.len(), "excluded pattern"));
        drop(table.insert("exclude".to_owned(), Value::Array(exclude)));
    }
    Ok(vec![Move {
        table,
        source,
        path: &["lint", "markdown"],
        beside: &[],
        proof: Proof::Loads,
        native: None,
        is_draft: false,
    }])
}

type Config = (&'static str, PathBuf, Map<String, Json>);

fn first(files: &Files, names: &[&'static str]) -> Result<Option<Config>> {
    for name in names {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        let config = read(name, &text).with_context(|| format!("invalid {name}"))?;
        return Ok(Some((name, path, config)));
    }
    Ok(None)
}

fn read(name: &str, text: &str) -> Result<Map<String, Json>> {
    let is_json = name.contains(".json") || text.trim_start().starts_with(['{', '/']);
    let config = if is_json {
        let read = jsonc_parser::parse_to_ast(
            text,
            &jsonc_parser::CollectOptions::default(),
            &jsonc_parser::ParseOptions::default(),
        )?;
        read.value.map_or(Json::Null, Json::from)
    } else {
        serde_yaml_ng::from_str(text)?
    };
    match config {
        Json::Object(config) => Ok(config),
        Json::Null => Ok(Map::new()),
        _ => anyhow::bail!("it holds no table of settings"),
    }
}

fn run_settings(
    config: Map<String, Json>,
    exclude: &mut Vec<Value>,
    source: &mut Source,
) -> Option<Map<String, Json>> {
    let mut settings = None;
    for (key, value) in config {
        match (key.as_str(), value) {
            ("config", Json::Object(config)) => settings = Some(config),
            ("ignores", Json::Array(patterns)) => {
                for pattern in patterns.iter().filter_map(Json::as_str) {
                    leave_out(pattern, exclude, source);
                }
            }
            ("globs", _) => source.lost(key, "rasp reads the files that end in .md or .markdown"),
            ("$schema" | "gitignore" | "noBanner" | "noProgress" | "showFound", _) => {
                source.dropped(key, "rasp does not need it");
            }
            _ => source.lost(key, NO_SETTING),
        }
    }
    settings
}

fn leave_out(pattern: &str, exclude: &mut Vec<Value>, source: &mut Source) {
    if pattern.starts_with('!') {
        source.lost(format!("ignored pattern {pattern}"), NO_SETTING);
    } else {
        exclude.push(pattern.into());
    }
}

fn rules(settings: Map<String, Json>, source: &mut Source) -> Table {
    let is_on = settings
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("default"))
        .is_none_or(|(_, value)| is_on(value));
    let mut table = Table::new();
    let mut written = Table::new();
    if is_on {
        drop(table.insert("default".to_owned(), "error".into()));
        for rule in REPORT_WHAT_FMT_WRITES {
            drop(written.insert(rule.to_owned(), "error".into()));
        }
    }
    for (key, value) in settings {
        if key.eq_ignore_ascii_case("default") || key == "$schema" {
            continue;
        }
        let mut meant = RULES
            .iter()
            .filter(|rule| rule.is_meant_by(&key))
            .peekable();
        if meant.peek().is_none() {
            source.lost(key, NO_SETTING);
            continue;
        }
        for rule in meant {
            let setting = setting(rule.id, &value, source);
            drop(written.insert(rule.id.to_owned(), setting));
        }
        source.imported(key);
    }
    if !written.is_empty() {
        drop(table.insert("rules".to_owned(), Value::Table(written)));
    }
    table
}

fn is_on(value: &Json) -> bool {
    !matches!(value, Json::Null | Json::Bool(false))
        && value.get("enabled") != Some(&Json::Bool(false))
}

fn setting(rule: &str, value: &Json, source: &mut Source) -> Value {
    if !is_on(value) {
        return "off".into();
    }
    let severity = value.as_str().or_else(|| value.get("severity")?.as_str());
    let level = if severity == Some("warning") {
        "warn"
    } else {
        "error"
    };
    let mut table = Table::new();
    for (option, value) in value.as_object().into_iter().flatten() {
        if matches!(option.as_str(), "enabled" | "severity") {
            continue;
        }
        let name = if option == "level" {
            "heading_level"
        } else {
            option
        };
        match Value::try_from(value) {
            Ok(value) if has_option(rule, name, &value) => {
                drop(table.insert(name.to_owned(), value));
            }
            _ => source.lost(format!("{rule}.{option}"), NO_SETTING),
        }
    }
    if table.is_empty() {
        return level.into();
    }
    if level != "error" {
        drop(table.insert("level".to_owned(), level.into()));
    }
    Value::Table(table)
}
