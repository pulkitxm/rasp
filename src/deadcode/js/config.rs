use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde_json::Value as Json;

use super::super::glob::{compile, expression};
use super::super::report::Kind;

pub(crate) const CONFIG_FILES: &[&str] = &[
    "knip.json",
    "knip.jsonc",
    ".knip.json",
    ".knip.jsonc",
    "knip.ts",
    "knip.js",
    "knip.config.ts",
    "knip.config.js",
];

#[derive(Debug, Clone, Default)]
pub(crate) enum PluginSetting {
    #[default]
    Auto,
    Off,
    Custom {
        config: Option<Vec<String>>,
        entry: Option<Vec<String>>,
        project: Option<Vec<String>>,
    },
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    pub(crate) entry: Option<Vec<String>>,
    pub(crate) project: Option<Vec<String>>,
    pub(crate) ignore: Vec<String>,
    pub(crate) ignore_dependencies: Vec<String>,
    pub(crate) ignore_binaries: Vec<String>,
    pub(crate) ignore_unresolved: Vec<String>,
    pub(crate) ignore_members: Vec<String>,
    pub(crate) ignore_exports_used_in_file: Option<bool>,
    pub(crate) include_entry_exports: Option<bool>,
    pub(crate) paths: BTreeMap<String, Vec<String>>,
    pub(crate) plugins: BTreeMap<String, PluginSetting>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct KnipConfig {
    pub(crate) file: Option<PathBuf>,
    pub(crate) root: Scope,
    pub(crate) workspaces: Vec<(String, Scope)>,
    pub(crate) ignore_workspaces: Vec<String>,
    pub(crate) include: Vec<String>,
    pub(crate) exclude: Vec<String>,
    pub(crate) rules: BTreeMap<String, String>,
    pub(crate) ignore_issues: Vec<(String, Vec<String>)>,
    pub(crate) notes: Vec<String>,
}

fn strings(value: Option<&Json>) -> Option<Vec<String>> {
    match value? {
        Json::String(s) => Some(vec![s.clone()]),
        Json::Array(items) => Some(
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        ),
        _ => None,
    }
}

fn issue_types(value: Option<&Json>) -> Vec<String> {
    strings(value)
        .unwrap_or_default()
        .into_iter()
        .filter(|kind| Kind::from_key(kind).is_some() || KNIP_ALONE.contains(&kind.as_str()))
        .collect()
}

pub(crate) const KNIP_ALONE: [&str; 3] = ["catalog", "catalogReferences", "subpaths"];

const LISTS: [&str; 11] = [
    "entry",
    "project",
    "ignore",
    "ignoreDependencies",
    "ignoreBinaries",
    "ignoreUnresolved",
    "ignoreMembers",
    "ignoreWorkspaces",
    "include",
    "exclude",
    "tags",
];

const NOT_APPLIED: [&str; 10] = [
    "compilers",
    "cycles",
    "ignoreCatalogs",
    "ignoreFiles",
    "ignoreGlobalBinaries",
    "includeSubpathExports",
    "isIncludeEntryExports",
    "preprocessor",
    "preprocessorOptions",
    "tags",
];

fn check(value: &Json, is_json: bool, notes: &mut Vec<String>) -> Result<()> {
    check_scope(value, is_json, notes)?;
    for (_, scope) in entries(value, "workspaces") {
        check_scope(scope, is_json, notes)?;
    }
    for (kind, level) in entries(value, "rules") {
        check_type(kind, "rules", notes);
        if !matches!(level.as_str(), Some("error" | "warn" | "off")) {
            bail!("`rules.{kind}` must be \"error\", \"warn\" or \"off\", not {level}");
        }
    }
    for key in ["include", "exclude"] {
        for kind in strings(value.get(key)).unwrap_or_default() {
            check_type(&kind, key, notes);
            if key == "include" && KNIP_ALONE.contains(&kind.as_str()) {
                notes.push(format!(
                    "rasp does not report `{kind}`, which is in `include`"
                ));
            }
        }
    }
    for (_, kinds) in entries(value, "ignoreIssues") {
        for kind in strings(Some(kinds)).unwrap_or_default() {
            check_type(&kind, "ignoreIssues", notes);
        }
    }
    Ok(())
}

fn entries<'v>(value: &'v Json, key: &str) -> impl Iterator<Item = (&'v String, &'v Json)> {
    let table = value.get(key).and_then(Json::as_object);
    table.into_iter().flatten()
}

fn check_type(kind: &str, place: &str, notes: &mut Vec<String>) {
    if Kind::from_key(kind).is_none() && !KNIP_ALONE.contains(&kind) {
        notes.push(format!("ignored unknown issue type `{kind}` in `{place}`"));
    }
}

fn check_scope(value: &Json, is_json: bool, notes: &mut Vec<String>) -> Result<()> {
    let is_list = |value: &Json| match value {
        Json::String(_) => true,
        Json::Array(items) => items.iter().all(Json::is_string),
        _ => false,
    };
    for (key, setting) in value.as_object().into_iter().flatten() {
        let key = key.as_str();
        if NOT_APPLIED.contains(&key) {
            notes.push(format!("rasp does not apply `{key}`"));
        } else if !SCOPE_KEYS.contains(&key) && !super::plugins::is_known(key) {
            notes.push(format!("ignored unknown setting `{key}`"));
        } else if is_json && LISTS.contains(&key) && !is_list(setting) {
            bail!("`{key}` must be a string or a list of strings, not {setting}");
        } else if is_json && key == "includeEntryExports" && !setting.is_boolean() {
            bail!("`{key}` must be true or false, not {setting}");
        } else if matches!(key, "workspaces" | "rules" | "ignoreIssues" | "paths")
            && !setting.is_object()
            && is_json
        {
            bail!("`{key}` must be an object, not {setting}");
        }
    }
    Ok(())
}

const SCOPE_KEYS: &[&str] = &[
    "entry",
    "project",
    "ignore",
    "ignoreDependencies",
    "ignoreBinaries",
    "ignoreUnresolved",
    "ignoreMembers",
    "ignoreExportsUsedInFile",
    "includeEntryExports",
    "paths",
    "workspaces",
    "ignoreWorkspaces",
    "include",
    "exclude",
    "rules",
    "ignoreIssues",
    "$schema",
    "compilers",
    "tags",
    "ignoreFiles",
    "treatConfigHintsAsErrors",
    "treatTagHintsAsErrors",
    "isIncludeEntryExports",
    "ignoreCatalogs",
];

fn scope(value: &Json) -> Scope {
    let mut scope = Scope {
        entry: strings(value.get("entry")),
        project: strings(value.get("project")),
        ignore: strings(value.get("ignore")).unwrap_or_default(),
        ignore_dependencies: strings(value.get("ignoreDependencies")).unwrap_or_default(),
        ignore_binaries: strings(value.get("ignoreBinaries")).unwrap_or_default(),
        ignore_unresolved: strings(value.get("ignoreUnresolved")).unwrap_or_default(),
        ignore_members: strings(value.get("ignoreMembers")).unwrap_or_default(),
        ignore_exports_used_in_file: value.get("ignoreExportsUsedInFile").map(|v| match v {
            Json::Bool(b) => *b,
            Json::Object(map) => map.values().any(|v| v.as_bool() == Some(true)),
            _ => false,
        }),
        include_entry_exports: value.get("includeEntryExports").and_then(Json::as_bool),
        ..Scope::default()
    };
    if let Some(Json::Object(paths)) = value.get("paths") {
        for (alias, targets) in paths {
            drop(
                scope
                    .paths
                    .insert(alias.clone(), strings(Some(targets)).unwrap_or_default()),
            );
        }
    }
    if let Json::Object(map) = value {
        for (key, setting) in map {
            if SCOPE_KEYS.contains(&key.as_str()) {
                continue;
            }
            let setting = match setting {
                Json::Bool(false) => PluginSetting::Off,
                Json::Bool(true) => PluginSetting::Auto,
                Json::String(_) | Json::Array(_) => PluginSetting::Custom {
                    config: strings(Some(setting)),
                    entry: None,
                    project: None,
                },
                Json::Object(fields) => PluginSetting::Custom {
                    config: strings(fields.get("config")),
                    entry: strings(fields.get("entry")),
                    project: strings(fields.get("project")),
                },
                _ => continue,
            };
            drop(scope.plugins.insert(key.clone(), setting));
        }
    }
    scope
}

fn read_value(path: &Path) -> Result<Option<Json>> {
    let source = crate::deadcode::read_text(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let is_json = path
        .extension()
        .is_some_and(|e| e == "json" || e == "jsonc");
    if is_json {
        let value: Json = crate::fmt::depth::json5(&source)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        return Ok(Some(value));
    }
    #[cfg(feature = "js")]
    {
        Ok(super::parse::config_object(path, &source))
    }
    #[cfg(not(feature = "js"))]
    {
        Ok(None)
    }
}

pub(crate) fn load(root: &Path, explicit: Option<&Path>) -> Result<KnipConfig> {
    let candidate = explicit.map_or_else(
        || {
            CONFIG_FILES
                .iter()
                .map(|name| root.join(name))
                .find(|path| rasp_write::is_there(path))
        },
        |path| Some(path.to_path_buf()),
    );
    let mut found = match candidate {
        Some(path) => {
            let value = read_value(&path)?;
            Some((path, value))
        }
        None => None,
    };
    {
        if found.is_none() {
            let manifest = root.join("package.json");
            if let Some(source) = crate::skipped::text(&manifest)
                && let Ok(value) = serde_json::from_str::<Json>(&source)
                && let Some(knip) = value.get("knip")
            {
                found = Some((manifest, Some(knip.clone())));
            }
        }
    }
    let Some((file, value)) = found else {
        return Ok(KnipConfig::default());
    };
    let name = file
        .file_name()
        .map_or_default(|name| name.to_string_lossy());
    let is_json = file
        .extension()
        .is_some_and(|e| e == "json" || e == "jsonc");
    let mut notes = Vec::new();
    match &value {
        Some(value) => check(value, is_json, &mut notes)
            .with_context(|| format!("invalid knip settings in {}", file.display()))?,
        None => notes.push("its settings cannot be read, so none of them apply".to_owned()),
    }
    let notes = notes.iter().map(|note| format!("{name}: {note}")).collect();
    let value = value.unwrap_or(Json::Null);
    let mut config = KnipConfig {
        notes,
        file: Some(file),
        root: scope(&value),
        ignore_workspaces: strings(value.get("ignoreWorkspaces")).unwrap_or_default(),
        include: issue_types(value.get("include")),
        exclude: issue_types(value.get("exclude")),
        ..KnipConfig::default()
    };
    if let Some(Json::Object(rules)) = value.get("rules") {
        for (key, level) in rules {
            if let Some(level) = level.as_str() {
                drop(config.rules.insert(key.clone(), level.to_owned()));
            }
        }
    }
    if let Some(Json::Object(issues)) = value.get("ignoreIssues") {
        for (pattern, types) in issues {
            config
                .ignore_issues
                .push((pattern.clone(), strings(Some(types)).unwrap_or_default()));
        }
    }
    if let Some(Json::Object(workspaces)) = value.get("workspaces") {
        for (pattern, ws) in workspaces {
            config.workspaces.push((pattern.clone(), scope(ws)));
        }
    }
    if let Some(root_scope) = config
        .workspaces
        .iter()
        .find(|(p, _)| p == ".")
        .map(|(_, s)| s.clone())
    {
        merge(&mut config.root, &root_scope);
    }
    Ok(config)
}

fn merge(base: &mut Scope, extra: &Scope) {
    if extra.entry.is_some() {
        base.entry.clone_from(&extra.entry);
    }
    if extra.project.is_some() {
        base.project.clone_from(&extra.project);
    }
    base.ignore.extend(extra.ignore.iter().cloned());
    base.ignore_dependencies
        .extend(extra.ignore_dependencies.iter().cloned());
    base.ignore_binaries
        .extend(extra.ignore_binaries.iter().cloned());
    base.ignore_unresolved
        .extend(extra.ignore_unresolved.iter().cloned());
    base.ignore_members
        .extend(extra.ignore_members.iter().cloned());
    if extra.ignore_exports_used_in_file.is_some() {
        base.ignore_exports_used_in_file = extra.ignore_exports_used_in_file;
    }
    if extra.include_entry_exports.is_some() {
        base.include_entry_exports = extra.include_entry_exports;
    }
    for (k, v) in &extra.paths {
        drop(base.paths.insert(k.clone(), v.clone()));
    }
    for (k, v) in &extra.plugins {
        drop(base.plugins.insert(k.clone(), v.clone()));
    }
}

impl KnipConfig {
    pub(crate) fn workspace(&self, path: &str) -> Scope {
        if path == "." {
            return self.root.clone();
        }
        let exact = self.workspaces.iter().find(|(p, _)| p == path);
        let chosen = exact.or_else(|| {
            self.workspaces
                .iter()
                .filter(|(p, _)| p != ".")
                .find(|(p, _)| compile(p).is_some_and(|r| r.is_match(path)))
        });
        let mut scope = Scope {
            ignore_dependencies: self.root.ignore_dependencies.clone(),
            ignore_binaries: self.root.ignore_binaries.clone(),
            ignore_unresolved: self.root.ignore_unresolved.clone(),
            ignore_members: self.root.ignore_members.clone(),
            ignore_exports_used_in_file: self.root.ignore_exports_used_in_file,
            include_entry_exports: self.root.include_entry_exports,
            plugins: self
                .root
                .plugins
                .iter()
                .filter(|(_, s)| matches!(s, PluginSetting::Off))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            ..Scope::default()
        };
        if let Some((_, ws)) = chosen {
            merge(&mut scope, ws);
        }
        scope
    }
}

pub(crate) fn matches_name(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim_end_matches('!');
        pattern
            .strip_prefix('/')
            .and_then(|p| p.rfind('/').map(|end| p.get(..end).unwrap_or("")))
            .map_or_else(
                || {
                    if pattern.contains(['*', '+', '\\', '(', '|', '{', '^', '$']) {
                        compile(pattern).is_some_and(|r| r.is_match(name))
                            || expression(pattern).is_some_and(|r| r.is_match(name))
                    } else {
                        pattern == name
                    }
                },
                |body| expression(body).is_some_and(|r| r.is_match(name)),
            )
    })
}
