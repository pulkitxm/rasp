use std::collections::{BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::named::{self, Group, Named};
use super::parse;
use super::{Patterns, config_matches, is_script, package_name, rel_path, source_candidates};

struct Bundler {
    name: &'static str,
    packages: &'static [&'static str],
    reads_patterns: bool,
}

const fn bundler(
    name: &'static str,
    packages: &'static [&'static str],
    reads_patterns: bool,
) -> Bundler {
    Bundler {
        name,
        packages,
        reads_patterns,
    }
}

const BUNDLERS: &[Bundler] = &[
    bundler("browserify", &["browserify"], false),
    bundler("electron-vite", &["electron-vite"], false),
    bundler("esbuild", &["esbuild"], true),
    bundler("laravel-mix", &["laravel-mix"], false),
    bundler("laravel-vite-plugin", &["laravel-vite-plugin"], false),
    bundler("microbundle", &["microbundle"], false),
    bundler("parcel", &["@parcel/core", "parcel"], false),
    bundler("rolldown", &["rolldown"], false),
    bundler("rollup", &["rollup"], false),
    bundler("rsbuild", &["@rsbuild/core"], false),
    bundler("rslib", &["@rslib/core"], true),
    bundler("rspack", &["@rspack/core"], false),
    bundler("terser", &["terser"], false),
    bundler("tsdown", &["tsdown"], true),
    bundler("tsup", &["tsup"], true),
    bundler("uglify-js", &["uglify-js"], false),
    bundler("unbuild", &["unbuild"], false),
    bundler("vite", &["vite"], false),
    bundler("webpack", &["@symfony/webpack-encore", "webpack"], false),
];

const NAMES_SOURCES: &str = "esbuild";

const TASK_RUNNERS: &[&str] = &["grunt", "gulp"];

const MOST_CONFIGS: usize = 50;

const LOADERS_OF_TASKS: [&str; 3] = ["requireDir", "loadTasks", "require-dir"];

static TASK_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is a literal")]
    Regex::new(
        r#"\b(?:requireDir|loadTasks|require\s*\(\s*["']require-dir["']\s*\))\s*\(\s*(?:["']([^"'\n]+)["']|(?:__dirname\s*)?\))(\s*,\s*\{[^}]*\brecurse\s*:\s*true)?"#,
    )
    .expect("the pattern is valid")
});

const LONGEST_CONFIG: u64 = 200_000;

pub(super) fn is_bundler(binary: &str) -> bool {
    BUNDLERS.iter().any(|tool| tool.name == binary)
}

pub(super) fn named_by_plugin(
    plugin: &str,
    config: &Path,
    root: &Path,
) -> Option<(Vec<PathBuf>, bool)> {
    let runs_tasks = TASK_RUNNERS.contains(&plugin);
    let bundler = BUNDLERS.iter().find(|tool| tool.name == plugin);
    if !runs_tasks && bundler.is_none() {
        return None;
    }
    let patterns = runs_tasks || bundler.is_some_and(|tool| tool.reads_patterns);
    let configs = configs_from(config);
    let is_config = config
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(plugin));
    let is_source = plugin == NAMES_SOURCES && !is_config;
    let is_complete = is_source || (runs_tasks && configs.is_complete);
    Some((named_in(configs, root, patterns, runs_tasks), is_complete))
}

pub(super) fn named_by_config(config: &Path, root: &Path) -> Vec<PathBuf> {
    let name = config.file_name().unwrap_or_default().to_string_lossy();
    let patterns = BUNDLERS
        .iter()
        .any(|tool| tool.reads_patterns && name.contains(tool.name));
    named_in(configs_from(config), root, patterns, false)
}

pub(super) fn named_by_script(script: &Path, root: &Path) -> Vec<PathBuf> {
    let packages = || {
        let bundlers = BUNDLERS.iter().flat_map(|tool| tool.packages);
        bundlers.chain(TASK_RUNNERS)
    };
    let names_one = |source: &str| {
        packages().any(|package| {
            source.match_indices(package).any(|(at, _)| {
                source
                    .get(..at)
                    .is_some_and(|before| before.ends_with(['"', '\'', '`']))
            })
        })
    };
    let source = is_short(script)
        .then(|| crate::skipped::text(script))
        .flatten();
    let Some(source) = source.filter(|source| names_one(source)) else {
        return Vec::new();
    };
    let first = named::read(script, super::build_settings::inlined(script, source));
    let bundles = first.imports.iter().any(|import| {
        package_name(import).is_some_and(|name| packages().any(|package| **package == name))
    });
    if bundles {
        named_in(configs_after(script, first), root, true, false)
    } else {
        Vec::new()
    }
}

pub(super) struct Configs {
    pub(super) files: Vec<PathBuf>,
    contents: Vec<Named>,
    texts: HashSet<PathBuf>,
    pub(super) packages: BTreeSet<String>,
    pub(super) tasks: Vec<PathBuf>,
    pub(super) is_complete: bool,
}

fn read(path: &Path) -> Named {
    let source = crate::skipped::text(path).unwrap_or_default();
    named::read(path, super::build_settings::inlined(path, source))
}

pub(super) fn configs_from(config: &Path) -> Configs {
    configs_after(config, read(config))
}

fn configs_after(config: &Path, first: Named) -> Configs {
    let mut configs = Configs {
        files: vec![config.to_path_buf()],
        contents: Vec::new(),
        texts: HashSet::new(),
        packages: BTreeSet::new(),
        tasks: Vec::new(),
        is_complete: true,
    };
    let mut seen: HashSet<PathBuf> = [config.to_path_buf()].into();
    let mut first = Some(first);
    while let Some(file) = configs.files.get(configs.contents.len()).cloned() {
        let mut named = first.take().unwrap_or_else(|| read(&file));
        configs.is_complete &= named.is_whole();
        let dir = file.parent().unwrap_or_else(|| Path::new("."));
        let text = std::mem::take(&mut named.source);
        let names_a_folder = LOADERS_OF_TASKS.iter().any(|loader| text.contains(loader));
        let calls = names_a_folder.then(|| TASK_FOLDER.captures_iter(&text));
        for call in calls.into_iter().flatten() {
            let start = call.get(0).map_or(0, |all| all.start());
            let before = text.get(..start).unwrap_or_default();
            let line = before.rsplit('\n').next().unwrap_or_default();
            if ["//", "*", "/*"]
                .iter()
                .any(|open| line.trim_start().starts_with(open))
            {
                continue;
            }
            let folder = call.get(1).map_or("", |folder| folder.as_str());
            let folder = folder.trim_start_matches("./").trim_end_matches('/');
            let is_here = matches!(folder, "" | ".");
            if is_here && config.parent() == Some(dir) {
                continue;
            }
            let folder = if is_here { dir } else { &below(dir, folder) };
            let inside = if call.get(2).is_some() { "**/*" } else { "*" };
            for found in config_matches(folder, &[inside.to_owned()]) {
                if !is_script(&found) || !seen.insert(found.clone()) {
                    continue;
                }
                configs.tasks.push(found.clone());
                if configs.files.len() < MOST_CONFIGS && is_short(&found) {
                    configs.files.push(found);
                } else {
                    configs.is_complete = false;
                }
            }
        }
        for import in std::mem::take(&mut named.imports) {
            if !import.starts_with('.') {
                _ = configs.packages.insert(import);
                continue;
            }
            let found: Vec<PathBuf> = source_candidates(dir, &import)
                .into_iter()
                .filter(|found| is_script(found) && is_short(found))
                .collect();
            configs.is_complete &= !found.is_empty();
            let is_text = named.texts.contains(&import);
            for found in found {
                if !is_text {
                    _ = configs.texts.remove(&found);
                }
                if seen.contains(&found) {
                    continue;
                }
                if configs.files.len() < MOST_CONFIGS {
                    if is_text {
                        _ = configs.texts.insert(found.clone());
                    }
                    _ = seen.insert(found.clone());
                    configs.files.push(found);
                } else {
                    configs.is_complete = false;
                }
            }
        }
        configs.contents.push(named);
    }
    configs
}

fn is_short(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|file| file.is_file() && file.len() <= LONGEST_CONFIG)
}

fn named_in(configs: Configs, root: &Path, patterns: bool, runs_tasks: bool) -> Vec<PathBuf> {
    let read = configs.files.iter().zip(&configs.contents);
    let named = read.enumerate().flat_map(|(at, (file, named))| {
        let is_imported = at > 0;
        let is_text = configs.texts.contains(file);
        let counts = |group: &&Group| {
            let is_named = group.is_entry || group.is_exported || runs_tasks;
            !is_imported
                || (is_named
                    && (!is_text
                        || group.is_in_call
                        || !(group.is_exported || group.is_only_exported)))
        };
        let patterns_of = |group: &Group| {
            let is_task = runs_tasks && (group.is_exported || named.runs_tasks);
            group.is_globbed || (patterns && (!is_imported || group.is_entry || is_task))
        };
        let dir = file.parent().unwrap_or(root);
        let mut folders = vec![dir.to_path_buf()];
        if dir != root {
            folders.push(root.to_path_buf());
        }
        folders.extend(named.folders.iter().map(|folder| below(dir, folder)));
        let mut found = Vec::new();
        for folder in &folders {
            for group in named.groups().iter().filter(counts) {
                let dir = group
                    .folder
                    .as_ref()
                    .map_or_else(|| folder.clone(), |inner| below(folder, inner));
                found.extend(existing(&dir, group, patterns_of(group), runs_tasks));
            }
        }
        found
    });
    named.chain(configs.tasks).collect()
}

fn copies_a_folder(group: &Group, pattern: &str) -> bool {
    let pattern = pattern.trim_start_matches("./");
    let (folder, last) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let folder = group
        .folder
        .as_deref()
        .filter(|folder| !folder.is_empty())
        .unwrap_or(folder);
    ["*", "*.*", "**"].contains(&last) && !folder.is_empty() && !folder.starts_with('*')
}

fn starts_in_a_folder(group: &Group, pattern: &str) -> bool {
    let is_in = |folder: &String| !matches!(folder.trim_matches(['.', '/']), "");
    group.folder.as_ref().is_some_and(is_in) || !pattern.trim_start_matches("./").starts_with('*')
}

fn names_scripts(pattern: &str) -> bool {
    let ending = pattern.rsplit('.').next().unwrap_or_default();
    ["[jt]s", "[tj]s"].iter().any(|both| ending.contains(both))
        || ending
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|ending| parse::SCRIPT_EXTENSIONS.contains(&ending))
}

pub(super) fn existing(dir: &Path, group: &Group, patterns: bool, copies: bool) -> Vec<PathBuf> {
    let (left_out, names): (Vec<&str>, Vec<&str>) = group
        .names
        .iter()
        .map(String::as_str)
        .partition(|name| name.starts_with('!'));
    let (globs, names): (Vec<&str>, Vec<&str>) =
        names.into_iter().partition(|name| named::is_pattern(name));
    let plain = |name: &str| {
        name.trim_start_matches("./")
            .trim_start_matches('/')
            .to_owned()
    };
    let mut scripts: Vec<PathBuf> = Vec::new();
    for name in names {
        let path = below(dir, name);
        if is_script(&path) {
            scripts.extend(path.is_file().then_some(path));
        } else if (group.is_entry || (group.is_exported && name.contains('/')))
            && !name.is_empty()
            && !path.is_file()
        {
            scripts.extend(without_ending(&path));
        }
    }
    let globs: Vec<String> = globs
        .into_iter()
        .filter(|glob| !copies || starts_in_a_folder(group, glob))
        .filter(|glob| names_scripts(glob) || (copies && copies_a_folder(group, glob)))
        .map(plain)
        .collect();
    if patterns && !globs.is_empty() {
        scripts.extend(
            config_matches(dir, &globs)
                .into_iter()
                .filter(|path| is_script(path)),
        );
    }
    let left_out: Vec<String> = left_out
        .into_iter()
        .map(|name| plain(name.trim_start_matches('!')))
        .collect();
    let left_out = Patterns::new(&left_out);
    scripts.retain(|path| !left_out.matches(&rel_path(dir, path)));
    scripts
}

fn without_ending(path: &Path) -> Option<PathBuf> {
    let file = |path: PathBuf| {
        let name = path.file_name()?.to_owned();
        parse::SCRIPT_EXTENSIONS
            .iter()
            .map(|ending| {
                let mut name = name.clone();
                name.push(".");
                name.push(ending);
                path.with_file_name(name)
            })
            .find(|path| path.is_file())
    };
    file(path.to_path_buf()).or_else(|| file(path.join("index")))
}

fn below(dir: &Path, name: &str) -> PathBuf {
    let mut path = dir.to_path_buf();
    for part in Path::new(name).components() {
        match part {
            Component::ParentDir => _ = path.pop(),
            Component::Normal(part) => path.push(part),
            Component::Prefix(_) | Component::RootDir | Component::CurDir => {}
        }
    }
    path
}
