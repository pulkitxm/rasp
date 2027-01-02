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

#[derive(Debug, Clone)]
pub(crate) enum UsedInFile {
    Every(bool),
    Kinds(Vec<String>),
}

impl UsedInFile {
    fn new(value: &Json) -> Self {
        match value {
            Json::Object(kinds) => Self::Kinds(
                kinds
                    .iter()
                    .filter(|(_, counts)| counts.as_bool() == Some(true))
                    .map(|(kind, _)| kind.clone())
                    .collect(),
            ),
            value => Self::Every(value.as_bool() == Some(true)),
        }
    }

    pub(crate) fn counts(&self, kind: &str) -> bool {
        match self {
            Self::Every(counts) => *counts,
            Self::Kinds(kinds) => kind != "unknown" && kinds.iter().any(|known| known == kind),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    pub(crate) entry: Option<Vec<String>>,
    pub(crate) project: Option<Vec<String>>,
    pub(crate) ignore: Vec<String>,
    pub(crate) ignore_files: Vec<String>,
    pub(crate) ignore_dependencies: Vec<String>,
    pub(crate) ignore_binaries: Vec<String>,
    pub(crate) ignore_unresolved: Vec<String>,
    pub(crate) ignore_members: Vec<String>,
    pub(crate) ignore_exports_used_in_file: Option<UsedInFile>,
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
    pub(crate) unread: Vec<String>,
    pub(crate) lost: Option<String>,
}

pub(crate) fn strings(value: Option<&Json>) -> Option<Vec<String>> {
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

const LISTS: [&str; 12] = [
    "entry",
    "project",
    "ignore",
    "ignoreFiles",
    "ignoreDependencies",
    "ignoreBinaries",
    "ignoreUnresolved",
    "ignoreMembers",
    "ignoreWorkspaces",
    "include",
    "exclude",
    "tags",
];

fn check(value: &Json, is_json: bool, notes: &mut Vec<String>) -> Result<()> {
    check_scope(value, is_json)?;
    for (_, scope) in entries(value, "workspaces") {
        check_scope(scope, is_json)?;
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

fn check_scope(value: &Json, is_json: bool) -> Result<()> {
    let is_list = |value: &Json| match value {
        Json::String(_) => true,
        Json::Array(items) => items.iter().all(Json::is_string),
        _ => false,
    };
    for (key, setting) in value.as_object().into_iter().flatten() {
        let key = key.as_str();
        if is_json && LISTS.contains(&key) && !is_list(setting) {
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
    "asyncCompilers",
    "cycles",
    "ignoreGlobalBinaries",
    "includeSubpathExports",
    "preprocessor",
    "preprocessorOptions",
    "isIncludeEntryExports",
    "ignoreCatalogs",
];

const UNREAD_KEYS: &[&str] = &[
    "asyncCompilers",
    "compilers",
    "cycles",
    "ignoreGlobalBinaries",
    "includeSubpathExports",
    "preprocessor",
    "preprocessorOptions",
    "tags",
    "treatConfigHintsAsErrors",
    "treatTagHintsAsErrors",
    "isIncludeEntryExports",
    "ignoreCatalogs",
];

fn unread(name: &str, value: Option<&Json>) -> Vec<String> {
    let Some(value) = value else {
        return vec![format!(
            "{name} is not a plain object, so rasp does not read it and uses the default settings"
        )];
    };
    let workspaces = value.get("workspaces").and_then(Json::as_object);
    let keys: std::collections::BTreeSet<&str> = workspaces
        .into_iter()
        .flat_map(serde_json::Map::values)
        .chain([value])
        .filter_map(Json::as_object)
        .flat_map(serde_json::Map::keys)
        .map(String::as_str)
        .filter(|key| {
            UNREAD_KEYS.contains(key)
                || !(SCOPE_KEYS.contains(key) || super::plugins::is_known(key))
        })
        .collect();
    let in_root = workspaces
        .and_then(|all| all.get(".")?.get("ignoreIssues"))
        .map(|_| {
            format!(
                "{name} sets `ignoreIssues` in the workspace `.`, which knip does not read; set it at the top instead"
            )
        });
    keys.into_iter()
        .map(|key| format!("{name} sets `{key}`, which rasp does not read"))
        .chain(in_root)
        .collect()
}

fn scope(value: &Json) -> Scope {
    let mut scope = Scope {
        entry: strings(value.get("entry")),
        project: strings(value.get("project")),
        ignore: strings(value.get("ignore")).unwrap_or_default(),
        ignore_files: strings(value.get("ignoreFiles")).unwrap_or_default(),
        ignore_dependencies: strings(value.get("ignoreDependencies")).unwrap_or_default(),
        ignore_binaries: strings(value.get("ignoreBinaries")).unwrap_or_default(),
        ignore_unresolved: strings(value.get("ignoreUnresolved")).unwrap_or_default(),
        ignore_members: strings(value.get("ignoreMembers")).unwrap_or_default(),
        ignore_exports_used_in_file: value.get("ignoreExportsUsedInFile").map(UsedInFile::new),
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

const LOST_WITHOUT_HARM: [&str; 3] = ["`asyncCompilers`", "`compilers`", "`syncCompilers`"];

fn said_to_be_lost(name: &str, value: Option<&Json>, mut lost: Vec<String>) -> Option<String> {
    if value.is_none() {
        return Some(name.to_owned());
    }
    lost.retain(|setting| !LOST_WITHOUT_HARM.contains(&setting.as_str()));
    (!lost.is_empty()).then(|| format!("all of {} in {name}", lost.join(", ")))
}

pub(super) fn lost_in(path: &Path, name: &str) -> Option<String> {
    read_value(path).map_or_else(
        |_| Some(name.to_owned()),
        |(value, lost)| said_to_be_lost(name, value.as_ref(), lost),
    )
}

pub(crate) fn read_value(path: &Path) -> Result<(Option<Json>, Vec<String>)> {
    let source = crate::deadcode::read_text(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let is_json = path
        .extension()
        .is_some_and(|e| e == "json" || e == "jsonc");
    if is_json {
        let value: Json = crate::deep_json::from_str(&source)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        return Ok((Some(value), Vec::new()));
    }
    #[cfg(feature = "js")]
    {
        Ok(super::parse::config_object_and_lost(path, &source))
    }
    #[cfg(not(feature = "js"))]
    {
        Ok((None, Vec::new()))
    }
}

pub(crate) fn load(root: &Path, explicit: Option<&Path>) -> Result<KnipConfig> {
    if let Some(config) = super::own::load(root, explicit)? {
        return Ok(config);
    }
    let explicit = explicit.filter(|path| !crate::config::is_own(path));
    let candidate = explicit.map_or_else(
        || {
            CONFIG_FILES
                .iter()
                .map(|name| root.join(name))
                .find(|path| rasp_write::is_there(path))
        },
        |path| Some(path.to_path_buf()),
    );
    let mut lost = Vec::new();
    let mut found = match candidate {
        Some(path) => {
            let (value, unknown) = read_value(&path)?;
            lost = unknown;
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
        return Ok(super::depcheck::load(root).unwrap_or_default());
    };
    let name = file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let is_json = file
        .extension()
        .is_some_and(|e| e == "json" || e == "jsonc");
    let mut unread = unread(&name, value.as_ref());
    let lost = said_to_be_lost(&name, value.as_ref(), lost);
    if let Some(lost) = lost.as_ref().filter(|_| value.is_some()) {
        unread.push(format!("rasp cannot work out {lost}"));
    }
    unread.extend(super::depcheck::left_unread(root, &name));
    if let Some(value) = &value {
        let mut notes = Vec::new();
        check(value, is_json, &mut notes)
            .with_context(|| format!("invalid knip settings in {}", file.display()))?;
        unread.extend(notes.iter().map(|note| format!("{name}: {note}")));
    }
    let value = value.unwrap_or(Json::Null);
    let mut config = KnipConfig {
        file: Some(file),
        root: scope(&value),
        ignore_workspaces: strings(value.get("ignoreWorkspaces")).unwrap_or_default(),
        include: issue_types(value.get("include")),
        exclude: issue_types(value.get("exclude")),
        unread,
        lost,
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
            if let Some(Json::Object(issues)) = ws.get("ignoreIssues")
                && pattern != "."
            {
                config
                    .ignore_issues
                    .extend(issues.iter().map(|(file, types)| {
                        let file = format!("{pattern}/{file}");
                        (file, strings(Some(types)).unwrap_or_default())
                    }));
            }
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
    base.ignore_files.extend(extra.ignore_files.iter().cloned());
    base.ignore_dependencies
        .extend(extra.ignore_dependencies.iter().cloned());
    base.ignore_binaries
        .extend(extra.ignore_binaries.iter().cloned());
    base.ignore_unresolved
        .extend(extra.ignore_unresolved.iter().cloned());
    base.ignore_members
        .extend(extra.ignore_members.iter().cloned());
    if extra.ignore_exports_used_in_file.is_some() {
        base.ignore_exports_used_in_file
            .clone_from(&extra.ignore_exports_used_in_file);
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
            ignore_exports_used_in_file: self.root.ignore_exports_used_in_file.clone(),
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
