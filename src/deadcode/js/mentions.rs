use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;
use serde_json::Value as Json;

use super::fix::Plan;
use super::rel_path;

const MOST_BYTES: u64 = 2 << 20;
const LINTERS: &[&str] = &[
    "biome",
    "cspell",
    "dprint",
    "eslint",
    "jscpd",
    "knip",
    "oxfmt",
    "oxlint",
    "prettier",
    "rasp",
    "remark",
    "standard",
    "stylelint",
    "tsc",
    "xo",
];
const RUNNERS: &[&str] = &[
    "--test",
    "ava",
    "cypress",
    "jasmine",
    "jest",
    "karma",
    "mocha",
    "playwright",
    "tap",
    "tape",
    "vitest",
];
const BUILDERS: &[&str] = &[
    "Gruntfile",
    "brunch",
    "esbuild",
    "gulpfile",
    "jasmine",
    "karma",
    "protractor",
    "rollup",
    "webpack",
    "wdio",
];
const RUN_BY_NAME: &[&str] = &[
    "bench", "e2e", "example", "fixture", "spec", "stories", "test",
];
const UNRELATED_KEYS: &[&str] = &[
    "bundleDependencies",
    "dependencies",
    "devDependencies",
    "eslintConfig",
    "eslintIgnore",
    "files",
    "keywords",
    "lint-staged",
    "optionalDependencies",
    "peerDependencies",
    "prettier",
    "sideEffects",
    "size-limit",
];
const UNRELATED_NAMES: &[&str] = &[
    ".editorconfig",
    ".eslintrc",
    ".gitattributes",
    ".oxlintrc",
    ".prettierrc",
    "CODEOWNERS",
    "biome.json",
    "bun.lock",
    "eslint.config.",
    "jsconfig",
    "knip.",
    "npm-shrinkwrap.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "prettier.config.",
    "rasp.toml",
    "tsconfig",
    "yarn.lock",
];
const PROSE: &[&str] = &["adoc", "map", "markdown", "md", "rst", "svg", "txt"];

#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub(crate) files: usize,
    pub(crate) exports: usize,
    pub(crate) dependencies: usize,
    pub(crate) example: Option<(PathBuf, PathBuf)>,
}

struct Text {
    path: PathBuf,
    rel: String,
    body: String,
    commands: Vec<String>,
    globs: Vec<String>,
}

struct Target {
    path: PathBuf,
    parts: Vec<String>,
}

#[derive(Default)]
struct Index<'t> {
    names: HashMap<&'t str, Vec<usize>>,
    stems: HashMap<&'t str, Vec<usize>>,
    folders: HashMap<&'t str, Vec<usize>>,
}

pub(crate) fn keep_what_is_named(plan: &mut Plan, root: &Path, removes_files: bool) -> Kept {
    if plan.files.is_empty() {
        return Kept::default();
    }
    plan.files.retain(|path| !is_config(path));
    let texts = texts(root);
    let unused: BTreeSet<PathBuf> = plan.files.iter().cloned().collect();
    let targets: Vec<Target> = unused
        .iter()
        .chain(plan.exports.iter().map(|removal| &removal.path))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|path| Target {
            path: path.clone(),
            parts: parts(&rel_path(root, path)),
        })
        .collect();
    let index = index(&targets);
    let named: Vec<BTreeSet<usize>> = texts
        .par_iter()
        .map(|text| mentioned(text, &targets, &index))
        .collect();
    let mut kept: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    if removes_files {
        spread(&unused, &texts, &targets, &named, &mut kept);
    } else {
        kept.extend(unused.iter().map(|path| (path.clone(), path.clone())));
    }
    let mut result = Kept::default();
    if removes_files {
        result.files = kept.len();
        result.example = kept
            .iter()
            .next()
            .map(|(file, namer)| (file.clone(), namer.clone()));
        plan.files.retain(|path| !kept.contains_key(path));
    }
    let staying: Vec<(&Text, &BTreeSet<usize>)> = texts
        .iter()
        .zip(&named)
        .filter(|(text, _)| kept.contains_key(&text.path))
        .collect();
    let exports = plan.exports.len();
    plan.exports.retain(|removal| {
        !staying.iter().any(|(text, named)| {
            named
                .iter()
                .any(|at| targets.get(*at).is_some_and(|t| t.path == removal.path))
                && (removal.name == "default"
                    || text.body.contains('*')
                    || has_word(&text.body, &removal.name))
        })
    });
    result.exports = exports - plan.exports.len();
    let dependencies = plan.dependencies.len();
    let commands: Vec<&String> = texts.iter().flat_map(|text| &text.commands).collect();
    plan.dependencies.retain(|(_, _, name)| {
        let package = name.strip_prefix("@types/").unwrap_or(name);
        !staying.iter().any(|(text, _)| imports(&text.body, package))
            && !commands
                .iter()
                .any(|line| words(line).any(|w| w == package))
    });
    result.dependencies = dependencies - plan.dependencies.len();
    result
}

fn is_config(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with('.')
        || name.contains(".config.")
        || name.contains(".conf.")
        || BUILDERS.contains(&stem(&name))
}

fn spread(
    unused: &BTreeSet<PathBuf>,
    texts: &[Text],
    targets: &[Target],
    named: &[BTreeSet<usize>],
    kept: &mut BTreeMap<PathBuf, PathBuf>,
) {
    let mut waiting: Vec<usize> = (0..texts.len())
        .filter(|at| texts.get(*at).is_some_and(|t| !unused.contains(&t.path)))
        .collect();
    let places: HashMap<&Path, usize> = texts
        .iter()
        .enumerate()
        .map(|(at, text)| (text.path.as_path(), at))
        .collect();
    while let Some(at) = waiting.pop() {
        let (Some(text), Some(reached)) = (texts.get(at), named.get(at)) else {
            continue;
        };
        for target in reached.iter().filter_map(|at| targets.get(*at)) {
            if !unused.contains(&target.path) || kept.contains_key(&target.path) {
                continue;
            }
            drop(kept.insert(target.path.clone(), text.path.clone()));
            waiting.extend(places.get(target.path.as_path()));
        }
    }
}

fn texts(root: &Path) -> Vec<Text> {
    let files: Vec<PathBuf> = ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| entry.file_name() != "node_modules" && entry.file_name() != ".git")
        .build()
        .filter_map(|entry| {
            entry
                .map_err(|error| crate::skipped::walk_error(&error))
                .ok()
        })
        .filter(|entry| {
            entry
                .file_type()
                .is_some_and(crate::engine::is_regular_file)
        })
        .filter(|entry| entry.metadata().is_ok_and(|meta| meta.len() <= MOST_BYTES))
        .map(ignore::DirEntry::into_path)
        .filter(|path| names_code(path))
        .collect();
    files
        .into_par_iter()
        .filter_map(|path| {
            let bytes = crate::engine::read_bytes(&path)?;
            if crate::engine::is_binary(&bytes) {
                return None;
            }
            let body = String::from_utf8_lossy(&bytes).into_owned();
            let rel = rel_path(root, &path);
            if !path.ends_with("package.json") {
                let is_code = super::is_script(&path);
                let commands = body
                    .lines()
                    .filter(|line| !is_code && runs(line, RUNNERS) && !runs(line, LINTERS))
                    .map(str::to_owned)
                    .collect();
                let globs = globs(&path, &body);
                return Some(Text {
                    path,
                    rel,
                    body,
                    commands,
                    globs,
                });
            }
            let manifest: Json = serde_json::from_str(body.trim_start_matches('\u{feff}')).ok()?;
            let (body, commands) = manifest_text(&manifest);
            Some(Text {
                path,
                rel,
                body,
                commands,
                globs: published(&manifest),
            })
        })
        .collect()
}

fn globs(path: &Path, body: &str) -> Vec<String> {
    static QUOTED: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"["'`]([^"'`\s!]*\*[^"'`\s]*)["'`]"#).ok());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_builder = BUILDERS.iter().any(|start| name.starts_with(start));
    let is_config = super::is_script(path)
        || path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("json" | "toml")));
    if !is_config && !is_builder {
        return Vec::new();
    }
    let Some(quoted) = QUOTED.as_ref() else {
        return Vec::new();
    };
    quoted
        .captures_iter(body)
        .filter_map(|found| found.get(1))
        .map(|glob| glob.as_str().to_owned())
        .filter(|glob| {
            glob.contains('/') && (is_builder || RUN_BY_NAME.iter().any(|word| glob.contains(word)))
        })
        .collect()
}

fn published(manifest: &Json) -> Vec<String> {
    if manifest.get("private").and_then(Json::as_bool) == Some(true)
        || manifest.get("exports").is_some()
        || manifest.get("name").is_none()
    {
        return Vec::new();
    }
    let files = manifest.get("files").and_then(Json::as_array);
    files
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .map(|entry| entry.trim_end_matches('/'))
        .filter(|entry| !entry.is_empty() && !entry.starts_with('!'))
        .flat_map(|entry| [entry.to_owned(), format!("{entry}/**")])
        .collect()
}

fn names_code(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_prose = path
        .extension()
        .is_some_and(|ext| PROSE.iter().any(|prose| ext.eq_ignore_ascii_case(prose)));
    !is_prose
        && !name.ends_with("ignore")
        && !UNRELATED_NAMES.iter().any(|start| name.starts_with(start))
}

fn manifest_text(manifest: &Json) -> (String, Vec<String>) {
    let mut body = Vec::new();
    let mut commands = Vec::new();
    for (key, value) in manifest.as_object().into_iter().flatten() {
        if key == "scripts" {
            let scripts = value.as_object().into_iter().flatten();
            for script in scripts.filter_map(|(_, script)| script.as_str()) {
                commands.extend(
                    script
                        .split([';', '|', '&'])
                        .filter(|command| !runs(command, LINTERS))
                        .map(str::to_owned),
                );
            }
        } else if !UNRELATED_KEYS.contains(&key.as_str()) {
            add_strings(value, &mut body);
        }
    }
    body.extend(commands.iter().cloned());
    (body.join("\n"), commands)
}

fn add_strings(value: &Json, out: &mut Vec<String>) {
    match value {
        Json::String(text) => out.push(text.clone()),
        Json::Array(items) => items.iter().for_each(|item| add_strings(item, out)),
        Json::Object(map) => map.iter().for_each(|(_, item)| add_strings(item, out)),
        _ => {}
    }
}

fn runs(command: &str, programs: &[&str]) -> bool {
    words(command).any(|word| {
        let name = word.rsplit('/').next().unwrap_or(word);
        programs.contains(&name)
    })
}

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|char: char| char.is_whitespace() || matches!(char, '"' | '\'' | '`' | '(' | ')'))
        .filter(|word| !word.is_empty())
}

fn parts(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

fn stem(name: &str) -> &str {
    let name = name.strip_suffix(".d.ts").unwrap_or(name);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| if stem.is_empty() { name } else { stem })
}

fn index(targets: &[Target]) -> Index<'_> {
    let mut index = Index::default();
    for (at, target) in targets.iter().enumerate() {
        let Some(name) = target.parts.last() else {
            continue;
        };
        index.names.entry(name).or_default().push(at);
        index.stems.entry(stem(name)).or_default().push(at);
        if stem(name) == "index"
            && let Some(folder) = target.parts.iter().rev().nth(1)
        {
            index.folders.entry(folder).or_default().push(at);
        }
    }
    index
}

fn mentioned(text: &Text, targets: &[Target], index: &Index<'_>) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let folder: Vec<String> = match text.rel.rsplit_once('/') {
        Some((folder, _)) => parts(folder),
        None => Vec::new(),
    };
    for token in tokens(&text.body) {
        for (at, whole) in possible(token, index) {
            let Some(target) = targets.get(at) else {
                continue;
            };
            if target.path != text.path && leads_to(token, &folder, target, whole) {
                _ = found.insert(at);
            }
        }
    }
    if text.body.contains("readdir") && loads_by_name(&text.body) {
        let named: HashSet<&str> = tokens(&text.body).collect();
        found.extend(numbered(targets).filter_map(|(at, target)| {
            let above = target
                .parts
                .split_last()
                .map_or(&[][..], |(_, above)| above);
            above
                .iter()
                .any(|part| named.contains(part.as_str()))
                .then_some(at)
        }));
    }
    for command in &text.commands {
        add_arguments(command, &folder, targets, &mut found);
    }
    for glob in &text.globs {
        add_matches(glob, &folder, targets, &mut found);
    }
    found
}

fn loads_by_name(text: &str) -> bool {
    ["require(", "import("].iter().any(|load| {
        text.match_indices(load).any(|(at, _)| {
            let argument = text.get(at + load.len()..).unwrap_or_default();
            !argument.trim_start().starts_with(['"', '\''])
        })
    })
}

fn numbered(targets: &[Target]) -> impl Iterator<Item = (usize, &Target)> {
    targets.iter().enumerate()
}

fn add_matches(glob: &str, folder: &[String], targets: &[Target], found: &mut BTreeSet<usize>) {
    let mut start = folder;
    let mut rest = glob;
    loop {
        if let Some(inner) = rest.strip_prefix("./") {
            rest = inner;
        } else if let Some(inner) = rest.strip_prefix("../") {
            rest = inner;
            start = start.split_last().map_or(&[][..], |(_, above)| above);
        } else {
            break;
        }
    }
    let rest = rest.trim_start_matches('/');
    let Some(glob) = super::super::glob::compile(rest) else {
        return;
    };
    found.extend(numbered(targets).filter_map(|(at, target)| {
        let inside = target.parts.strip_prefix(start)?.join("/");
        glob.is_match(&inside).then_some(at)
    }));
}

fn add_arguments(
    command: &str,
    folder: &[String],
    targets: &[Target],
    found: &mut BTreeSet<usize>,
) {
    let has_runner = runs(command, RUNNERS);
    for word in words(command) {
        let argument = word.trim_start_matches("./").trim_end_matches('/');
        let is_glob = argument.contains('*');
        if argument.is_empty() || !(is_glob || has_runner) {
            continue;
        }
        let glob = is_glob
            .then(|| super::super::glob::compile(argument))
            .flatten();
        found.extend(numbered(targets).filter_map(|(at, target)| {
            let inside = target.parts.strip_prefix(folder)?.join("/");
            let is_named = glob.as_ref().map_or_else(
                || {
                    inside
                        .strip_prefix(argument)
                        .is_some_and(|rest| rest.starts_with('/'))
                },
                |glob| glob.is_match(&inside),
            );
            is_named.then_some(at)
        }));
    }
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|char: char| {
        !(char.is_alphanumeric()
            || matches!(char, '_' | '.' | '-' | '/' | '@' | '+' | '~' | '$' | '#'))
    })
    .map(|token| token.trim_end_matches(['.', '/']))
    .filter(|token| !token.is_empty())
}

fn possible<'i>(token: &str, index: &'i Index<'_>) -> impl Iterator<Item = (usize, bool)> + 'i {
    let last = token.rsplit('/').next().unwrap_or(token);
    let has_folder = token.contains('/');
    let by_name = index.names.get(last).into_iter().flatten();
    let is_script = last
        .rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "js" | "mjs" | "cjs" | "jsx"));
    let bare = if is_script { stem(last) } else { last };
    let by_stem = index.stems.get(bare).filter(|_| has_folder);
    let by_folder = index.folders.get(last).filter(|_| has_folder);
    by_name
        .chain(by_stem.into_iter().flatten())
        .map(|at| (*at, true))
        .chain(by_folder.into_iter().flatten().map(|at| (*at, false)))
}

fn leads_to(token: &str, folder: &[String], target: &Target, whole: bool) -> bool {
    let depth = target.parts.len() - usize::from(whole);
    let above = target.parts.get(..depth).unwrap_or_default();
    let above = if whole {
        above
    } else {
        above.split_last().map_or(&[][..], |(_, above)| above)
    };
    let named: Vec<&str> = token.split('/').collect();
    let Some((_, steps)) = named.split_last() else {
        return false;
    };
    if token.starts_with("./") || token.starts_with("../") {
        return [folder, &[]]
            .into_iter()
            .any(|start| walked(start, steps).is_some_and(|path| path == above));
    }
    let steps: Vec<&str> = steps
        .iter()
        .copied()
        .skip_while(|step| step.is_empty() || step.starts_with(['@', '~', '#', '$']))
        .collect();
    if steps.is_empty() {
        let is_index = target
            .parts
            .last()
            .is_some_and(|name| stem(name) == "index");
        return if is_index {
            above == folder
        } else {
            above.starts_with(folder)
        };
    }
    (steps.len() <= above.len() || token.starts_with('/'))
        && !above.is_empty()
        && steps
            .iter()
            .rev()
            .zip(above.iter().rev())
            .all(|(step, part)| step == part)
}

fn walked<'p>(start: &'p [String], steps: &[&'p str]) -> Option<Vec<&'p str>> {
    let mut path: Vec<&str> = start.iter().map(String::as_str).collect();
    for step in steps {
        match *step {
            "." | "" => {}
            ".." => _ = path.pop()?,
            step => path.push(step),
        }
    }
    Some(path)
}

fn has_word(text: &str, word: &str) -> bool {
    let is_part = |char: char| char.is_alphanumeric() || char == '_' || char == '$';
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + word.len()..)
            .and_then(|text| text.chars().next());
        !before.is_some_and(is_part) && !after.is_some_and(is_part)
    })
}

fn imports(text: &str, package: &str) -> bool {
    text.match_indices(package).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + package.len()..)
            .and_then(|text| text.chars().next());
        matches!(before, Some('"' | '\'' | '`')) && matches!(after, Some('"' | '\'' | '`' | '/'))
    })
}
