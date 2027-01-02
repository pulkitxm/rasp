use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::config::{CONFIG_FILES, KnipConfig, PluginSetting, Scope, UsedInFile, lost_in};
use crate::config::{Own, own_table};
use crate::deadcode::report::Kind;
use crate::deadcode::settings::{self, Plugin, Settings, Workspace};
use crate::diagnostic::Severity;

pub(super) const TABLE: &str = "deadcode";

pub(super) fn load(root: &Path, explicit: Option<&Path>) -> Result<Option<KnipConfig>> {
    if explicit.is_some_and(|path| !crate::config::is_own(path)) {
        return Ok(None);
    }
    let Some(own) = own_table::<Settings>(root, explicit, TABLE)? else {
        return Ok(None);
    };
    own.settings.validate()?;
    let real = |dir: &Path| dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let is_named = explicit.or_else(crate::config::named).is_some();
    let below = if is_named {
        let (above, root) = (real(&own.dir), real(root));
        crate::engine::below(&above, &root)
            .map_or_else(String::new, |_| crate::engine::relative(&above, &root))
    } else {
        crate::engine::relative(&own.dir, root)
    };
    let others = other_files(root);
    if !is_named && !below.is_empty() && !others.is_empty() && !names_project(&own.settings, &below)
    {
        return Ok(None);
    }
    let mut config = converted(&own, &below, &others);
    config.lost = lost_beside(root, &others);
    Ok(Some(config))
}

fn converted(own: &Own<Settings>, below: &str, others: &[String]) -> KnipConfig {
    let whole = of_folder(&own.settings);
    let mut config = if below.is_empty() {
        whole
    } else {
        seen_from(&whole, below)
    };
    let name = own.file.file_name().unwrap_or_default().to_string_lossy();
    config.unread = others
        .iter()
        .map(|other| format!("{other} is no longer read, because {name} has a [{TABLE}] table"))
        .collect();
    config.file = Some(own.file.clone());
    config
}

fn lost_beside(root: &Path, others: &[String]) -> Option<String> {
    let lost = CONFIG_FILES
        .iter()
        .filter(|name| others.iter().any(|other| other == *name))
        .find_map(|name| lost_in(&root.join(name), name))?;
    Some(format!(
        "{lost}; delete that file once the [{TABLE}] table says all that it says"
    ))
}

fn other_files(root: &Path) -> Vec<String> {
    let mut found: Vec<String> = CONFIG_FILES
        .iter()
        .filter(|name| rasp_write::is_there(&root.join(name)))
        .map(|name| (*name).to_owned())
        .collect();
    let package = crate::engine::read_text(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if package.is_some_and(|package| package.get("knip").is_some()) {
        found.push("the `knip` key of package.json".to_owned());
    }
    found.extend(super::depcheck::file_name(root));
    found
}

pub(super) fn left_in(root: &Path, folders: impl Iterator<Item = PathBuf>) -> Vec<String> {
    folders
        .filter(|dir| dir != root)
        .flat_map(|dir| crate::config::FILE_NAMES.map(|name| dir.join(name)))
        .filter(|file| {
            crate::engine::read_text(file)
                .ok()
                .and_then(|text| text.parse::<toml::Table>().ok())
                .is_some_and(|table| table.contains_key(TABLE))
        })
        .map(|file| {
            let folder = file.parent().map_or_default(|dir| crate::engine::relative(root, dir));
            format!(
                "the [{TABLE}] table in {} is not read, because the project starts further up; put its settings under [{TABLE}.workspaces.\"{folder}\"] there",
                crate::engine::relative(root, &file),
            )
        })
        .collect()
}

fn names_project(settings: &Settings, below: &str) -> bool {
    settings.workspaces.keys().any(|pattern| {
        pattern == below
            || crate::deadcode::glob::compile(pattern).is_some_and(|glob| glob.is_match(below))
    })
}

fn of_folder(settings: &Settings) -> KnipConfig {
    let mut workspaces: Vec<(String, Scope)> = settings
        .workspaces
        .iter()
        .map(|(pattern, workspace)| (pattern.clone(), scope(workspace)))
        .collect();
    workspaces.sort_by_key(|(pattern, _)| std::cmp::Reverse(pattern.len()));
    let issues = |issues: &BTreeMap<String, Vec<Kind>>, folder: Option<&str>| {
        issues
            .iter()
            .map(|(file, kinds)| {
                let file = folder.map_or_else(|| file.clone(), |folder| format!("{folder}/{file}"));
                (file, keys(kinds))
            })
            .collect::<Vec<_>>()
    };
    let mut ignore_issues = issues(&settings.ignore_issues, None);
    for (pattern, workspace) in &settings.workspaces {
        ignore_issues.extend(issues(&workspace.ignore_issues, Some(pattern)));
    }
    KnipConfig {
        file: None,
        root: scope(&Workspace::from(settings)),
        workspaces,
        ignore_workspaces: settings.ignore_workspaces.clone(),
        include: keys(&settings.include),
        exclude: keys(&settings.exclude),
        rules: settings
            .rules
            .iter()
            .map(|(kind, level)| (kind.key().to_owned(), level_name(*level).to_owned()))
            .collect(),
        ignore_issues,
        unread: Vec::new(),
        lost: None,
    }
}

fn seen_from(whole: &KnipConfig, below: &str) -> KnipConfig {
    let mut root = whole.workspace(below);
    let moved = |patterns: &[String]| {
        patterns
            .iter()
            .flat_map(|pattern| inside(pattern, below))
            .collect::<Vec<_>>()
    };
    let chosen = |patterns: Option<&Vec<String>>| {
        patterns
            .map(|patterns| moved(patterns))
            .filter(|patterns| !patterns.is_empty())
    };
    root.entry = root.entry.or_else(|| chosen(whole.root.entry.as_ref()));
    root.project = root.project.or_else(|| chosen(whole.root.project.as_ref()));
    root.ignore.extend(moved(&whole.root.ignore));
    root.ignore_files.extend(moved(&whole.root.ignore_files));
    KnipConfig {
        root,
        workspaces: whole
            .workspaces
            .iter()
            .flat_map(|(pattern, scope)| {
                let rests = inside(pattern, below).into_iter();
                rests.map(|rest| (rest, scope.clone()))
            })
            .collect(),
        ignore_workspaces: moved(&whole.ignore_workspaces),
        ignore_issues: whole
            .ignore_issues
            .iter()
            .flat_map(|(file, kinds)| {
                let rests = inside(file, below).into_iter();
                rests.map(|rest| (rest, kinds.clone()))
            })
            .collect(),
        ..whole.clone()
    }
}

fn inside(pattern: &str, below: &str) -> Vec<String> {
    let (not, glob) = pattern
        .strip_prefix('!')
        .map_or(("", pattern), |glob| ("!", glob));
    let folders: Vec<&str> = below.split('/').collect();
    let mut found = BTreeSet::new();
    rests(glob.trim_start_matches("./"), &folders, &mut found);
    found.iter().map(|rest| format!("{not}{rest}")).collect()
}

fn rests(glob: &str, folders: &[&str], found: &mut BTreeSet<String>) {
    let Some((folder, deeper)) = folders.split_first().filter(|_| glob != "**") else {
        found.extend([glob.to_owned()]);
        return;
    };
    let Some((first, further)) = glob.split_once('/') else {
        return;
    };
    if first == "**" {
        rests(further, folders, found);
        rests(glob, deeper, found);
    } else if crate::deadcode::glob::compile(first).is_some_and(|first| first.is_match(folder)) {
        rests(further, deeper, found);
    }
}

const fn level_name(level: Severity) -> &'static str {
    match level {
        Severity::Off => "off",
        Severity::Warn => "warn",
        Severity::Error => "error",
    }
}

fn keys(kinds: &[Kind]) -> Vec<String> {
    kinds.iter().map(|kind| kind.key().to_owned()).collect()
}

impl From<&Settings> for Workspace {
    fn from(settings: &Settings) -> Self {
        Self {
            entry: settings.entry.clone(),
            project: settings.project.clone(),
            ignore: settings.ignore.clone(),
            ignore_files: settings.ignore_files.clone(),
            ignore_dependencies: settings.ignore_dependencies.clone(),
            ignore_binaries: settings.ignore_binaries.clone(),
            ignore_unresolved: settings.ignore_unresolved.clone(),
            ignore_members: settings.ignore_members.clone(),
            ignore_used_in_file: settings.ignore_used_in_file.clone(),
            ignore_issues: BTreeMap::new(),
            include_entry_exports: settings.include_entry_exports,
            paths: settings.paths.clone(),
            plugins: settings.plugins.clone(),
        }
    }
}

fn scope(workspace: &Workspace) -> Scope {
    Scope {
        entry: workspace.entry.clone(),
        project: workspace.project.clone(),
        ignore: workspace.ignore.clone(),
        ignore_files: workspace.ignore_files.clone(),
        ignore_dependencies: workspace.ignore_dependencies.clone(),
        ignore_binaries: workspace.ignore_binaries.clone(),
        ignore_unresolved: workspace.ignore_unresolved.clone(),
        ignore_members: workspace.ignore_members.clone(),
        ignore_exports_used_in_file: workspace.ignore_used_in_file.as_ref().map(used_in_file),
        include_entry_exports: workspace.include_entry_exports,
        paths: workspace.paths.clone(),
        plugins: workspace
            .plugins
            .iter()
            .map(|(name, plugin)| (name.clone(), plugin_setting(plugin)))
            .collect(),
    }
}

fn used_in_file(used: &settings::UsedInFile) -> UsedInFile {
    match used {
        settings::UsedInFile::Every(every) => UsedInFile::Every(*every),
        settings::UsedInFile::Kinds(kinds) => {
            UsedInFile::Kinds(kinds.iter().map(|kind| kind.label().to_owned()).collect())
        }
    }
}

fn plugin_setting(plugin: &Plugin) -> PluginSetting {
    match plugin {
        Plugin::On(true) => PluginSetting::Auto,
        Plugin::On(false) => PluginSetting::Off,
        Plugin::Config(config) => PluginSetting::Custom {
            config: Some(config.clone()),
            entry: None,
            project: None,
        },
        Plugin::Files(files) => PluginSetting::Custom {
            config: files.config.clone(),
            entry: files.entry.clone(),
            project: files.project.clone(),
        },
    }
}
