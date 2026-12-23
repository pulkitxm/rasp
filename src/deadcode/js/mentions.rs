use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use regex::Regex;
use serde_json::Value as Json;

use super::super::glob::{Glob, compile};
use super::fix::{Plan, Removal};
use super::{is_script, rel_path};
use crate::skipped::is_excluded;

const BATCH: usize = 256;
const LONGEST_COMMAND: usize = 4096;
const NOT_RUN: &[&str] = &[
    "biome",
    "cspell",
    "del",
    "depcheck",
    "documentation",
    "dprint",
    "eslint",
    "formatjs",
    "git",
    "i18next",
    "jsdoc",
    "jscpd",
    "jscs",
    "jshint",
    "knip",
    "oxfmt",
    "oxlint",
    "prettier",
    "rasp",
    "remark",
    "rimraf",
    "rm",
    "standard",
    "stylelint",
    "tsc",
    "tslint",
    "typedoc",
    "xo",
];
const RULES: &str = "--rulesdir";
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
const TEST_RUNNERS: &[&str] = &["ava", "cypress", "jest", "playwright", "vitest"];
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
    "description",
    "devDependencies",
    "eslintIgnore",
    "files",
    "keywords",
    "name",
    "optionalDependencies",
    "peerDependencies",
    "sideEffects",
    "size-limit",
];
const NEVER_RUN: &[&str] = &[
    ".editorconfig",
    ".gitattributes",
    "CODEOWNERS",
    "bun.lock",
    "npm-shrinkwrap.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
];
const CHECKERS: &[&str] = &[
    ".eslintrc",
    ".oxlintrc",
    ".prettierrc",
    "biome.json",
    "eslint.config.",
    "jsconfig",
    "knip.",
    "prettier.config.",
    "rasp.toml",
    "tsconfig",
];
const COVERERS: &[&str] = &[
    ".babelrc",
    ".nycrc",
    "babel.",
    "jest.",
    "nyc.",
    "playwright.",
    "postcss.",
    "tailwind.",
    "vitest.",
];
const PROSE: &[&str] = &["adoc", "log", "map", "markdown", "md", "rst", "svg", "txt"];
const EXTENSIONS: &[&str] = &[
    "js", "ts", "jsx", "tsx", "mjs", "cjs", "mts", "cts", "vue", "svelte", "astro", "json",
];

#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub(crate) named: Vec<(PathBuf, PathBuf)>,
    pub(crate) apart: Vec<PathBuf>,
    pub(crate) exports: Vec<(String, PathBuf)>,
    pub(crate) dependencies: Vec<(String, PathBuf)>,
}

struct Target {
    path: PathBuf,
    lower: String,
    parts: Vec<String>,
    is_kept: AtomicBool,
}

impl Target {
    fn is_open(&self) -> bool {
        !self.is_kept.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
struct Index<'t> {
    targets: &'t [Target],
    names: HashMap<&'t str, Vec<usize>>,
    stems: HashMap<&'t str, Vec<usize>>,
    folders: HashMap<&'t str, BTreeSet<&'t [String]>>,
    odd: HashMap<&'t str, Vec<usize>>,
    dependencies: &'t [Dependency],
    exporters: BTreeSet<usize>,
}

struct Dependency {
    package: String,
    aliases: Vec<String>,
    types_of: Option<String>,
}

struct Text {
    path: PathBuf,
    named: BTreeSet<usize>,
    dependencies: BTreeSet<usize>,
    body: Option<String>,
}

#[derive(Default)]
struct Parts {
    body: String,
    exact: String,
    commands: Vec<String>,
    globs: Vec<String>,
    published: Vec<String>,
}

pub(crate) fn keep_what_is_named(
    plan: &mut Plan,
    root: &Path,
    types: &BTreeSet<String>,
    removes_files: bool,
) -> Kept {
    let removes_files = removes_files && (types.is_empty() || types.contains("files"));
    let mut result = Kept::default();
    plan.limit(types);
    if !removes_files {
        plan.files.clear();
    }
    if plan.unused.is_empty() && plan.exports.is_empty() && plan.dependencies.is_empty() {
        return result;
    }
    let (apart, removable) = std::mem::take(&mut plan.files)
        .into_iter()
        .partition(|path| is_config(path) || is_excluded(path));
    plan.files = removable;
    result.apart = apart;
    let top = root
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(root);
    let unused: HashSet<PathBuf> = plan.unused.iter().cloned().collect();
    let targets: Vec<Target> = plan
        .unused
        .iter()
        .chain(plan.exports.iter().map(|removal| &removal.path))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|path| target(top, path))
        .collect();
    let dependencies: Vec<Dependency> = plan
        .dependencies
        .iter()
        .map(|(manifest, _, name)| dependency(manifest, name))
        .collect();
    let mut index = index(&targets, &dependencies);
    let exporting: HashSet<&PathBuf> = plan.exports.iter().map(|removal| &removal.path).collect();
    index.exporters = numbered(&index)
        .filter(|(_, target)| exporting.contains(&target.path))
        .map(|(at, _)| at)
        .collect();
    let texts = texts(top, &index, &unused, &plan.files);
    result.named = spread(&plan.files, &texts, &targets);
    let stays: HashSet<&PathBuf> = result.named.iter().map(|(file, _)| file).collect();
    plan.files.retain(|path| !stays.contains(path));
    let gone: HashSet<&PathBuf> = plan.files.iter().collect();
    let staying: Vec<&Text> = texts
        .iter()
        .filter(|text| !gone.contains(&text.path))
        .collect();
    let bodies: Vec<&str> = staying
        .iter()
        .filter_map(|text| text.body.as_deref())
        .collect();
    let words: HashSet<&str> = bodies.iter().flat_map(|body| identifiers(body)).collect();
    let reached = |every: bool| -> HashSet<&Path> {
        staying
            .iter()
            .filter(|text| {
                let body = text.body.as_deref();
                body.is_some_and(|body| every || body.contains("* as "))
            })
            .flat_map(|text| &text.named)
            .filter_map(|at| targets.get(*at))
            .map(|target| target.path.as_path())
            .collect()
    };
    let (touched, whole) = (reached(true), reached(false));
    let (free, used) =
        std::mem::take(&mut plan.exports)
            .into_iter()
            .partition(|removal: &Removal| {
                let path = removal.path.as_path();
                let is_used = if removal.name == "default" {
                    touched.contains(path)
                } else {
                    words.contains(removal.name.as_str())
                };
                !is_used && !whole.contains(path)
            });
    plan.exports = free;
    result.exports = Vec::from_iter(used)
        .into_iter()
        .map(|removal: Removal| (removal.name, removal.path))
        .collect();
    let mut needed: BTreeMap<&str, &PathBuf> = BTreeMap::new();
    for text in &staying {
        let names = text
            .dependencies
            .iter()
            .filter_map(|at| dependencies.get(*at));
        for dependency in names {
            _ = needed.entry(&dependency.package).or_insert(&text.path);
        }
    }
    plan.dependencies
        .retain(|(_, _, name)| !needed.contains_key(name.as_str()));
    result.dependencies = needed
        .into_iter()
        .map(|(name, path)| (name.to_owned(), path.clone()))
        .collect();
    result
}

fn dependency(manifest: &Path, name: &str) -> Dependency {
    let installed = manifest
        .ancestors()
        .skip(1)
        .map(|folder| folder.join("node_modules").join(name).join("package.json"))
        .find_map(|path| crate::engine::read_text(path).ok())
        .and_then(|text| serde_json::from_str::<Json>(&text).ok());
    let commands = installed
        .as_ref()
        .map_or_default(|manifest| super::binaries::binary_names(name, manifest.get("bin")));
    let short = name.rsplit('/').next().unwrap_or(name);
    let scope = name.trim_start_matches('@').split('/').next();
    let scope = scope.filter(|_| short == "cli").map(str::to_owned);
    Dependency {
        package: name.to_owned(),
        aliases: std::iter::once(name.to_owned())
            .chain(commands)
            .chain(scope)
            .collect(),
        types_of: name.strip_prefix("@types/").map(str::to_owned),
    }
}

fn is_config(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with('.')
        || name.contains(".config.")
        || name.contains(".conf.")
        || BUILDERS.contains(&stem(&name))
}

fn spread(files: &[PathBuf], texts: &[Text], targets: &[Target]) -> Vec<(PathBuf, PathBuf)> {
    let removable: HashSet<&PathBuf> = files.iter().collect();
    let places: HashMap<&PathBuf, &Text> = texts.iter().map(|text| (&text.path, text)).collect();
    let mut kept: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    let mut waiting: Vec<&Text> = texts
        .iter()
        .filter(|text| !removable.contains(&text.path))
        .collect();
    while let Some(text) = waiting.pop() {
        for target in text.named.iter().filter_map(|at| targets.get(*at)) {
            if removable.contains(&target.path) && !kept.contains_key(&target.path) {
                drop(kept.insert(target.path.clone(), text.path.clone()));
                waiting.extend(places.get(&target.path));
            }
        }
    }
    kept.into_iter().collect()
}

fn target(top: &Path, path: &Path) -> Target {
    let lower = rel_path(top, path).to_lowercase();
    Target {
        path: path.to_path_buf(),
        parts: lower.split('/').map(str::to_owned).collect(),
        lower,
        is_kept: AtomicBool::new(false),
    }
}

fn stem(name: &str) -> &str {
    let name = name.strip_suffix(".d.ts").unwrap_or(name);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| if stem.is_empty() { name } else { stem })
}

fn index<'t>(targets: &'t [Target], dependencies: &'t [Dependency]) -> Index<'t> {
    let mut index = Index {
        targets,
        dependencies,
        ..Index::default()
    };
    for (at, target) in targets.iter().enumerate() {
        let Some((name, folder)) = target.parts.split_last() else {
            continue;
        };
        index.names.entry(name).or_default().push(at);
        index.stems.entry(stem(name)).or_default().push(at);
        if stem(name) == "index"
            && let Some(own) = folder.last()
        {
            index.stems.entry(own).or_default().push(at);
        }
        if !name.chars().all(is_token_char) {
            let piece = name
                .split(|char| !is_token_char(char))
                .map(|piece| piece.trim_end_matches('.'))
                .max_by_key(|piece| piece.len())
                .unwrap_or(name);
            index.odd.entry(piece).or_default().push(at);
        }
        for depth in 1..=folder.len() {
            let above = folder.get(..depth).unwrap_or_default();
            if let Some(own) = above.last() {
                _ = index.folders.entry(own).or_default().insert(above);
            }
        }
    }
    index
}

fn texts(
    top: &Path,
    index: &Index<'_>,
    unused: &HashSet<PathBuf>,
    removable: &[PathBuf],
) -> Vec<Text> {
    let mut files: Vec<PathBuf> = ignore::WalkBuilder::new(top)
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
        .map(ignore::DirEntry::into_path)
        .filter(|path| names_code(path))
        .collect();
    files.sort_by_cached_key(|path| (unused.contains(path), path.clone()));
    let mut found: Vec<Text> = Vec::with_capacity(files.len());
    let removable: HashSet<&PathBuf> = removable.iter().collect();
    for batch in files.chunks(BATCH) {
        let some: Vec<Text> = batch
            .par_iter()
            .filter_map(|path| read_text(top, path, index, unused))
            .collect();
        for text in some.iter().filter(|text| !removable.contains(&text.path)) {
            for at in &text.named {
                if let Some(target) = index.targets.get(*at)
                    && !index.exporters.contains(at)
                {
                    target.is_kept.store(true, Ordering::Relaxed);
                }
            }
        }
        found.extend(some);
    }
    found
}

fn read_text(
    top: &Path,
    path: &Path,
    index: &Index<'_>,
    unused: &HashSet<PathBuf>,
) -> Option<Text> {
    let bytes = crate::engine::read_bytes(path)?;
    let body = if is_script(path) {
        crate::deadcode::decode_quietly(bytes).0
    } else if crate::engine::is_binary(&bytes) {
        return None;
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let is_code = is_script(path);
    let is_unused = unused.contains(path);
    let parts = parts(path, &body);
    let (named, dependencies) = search(top, path, &parts, index, is_unused);
    Some(Text {
        body: (is_unused || (!is_code && !named.is_disjoint(&index.exporters))).then_some(body),
        path: path.to_path_buf(),
        named,
        dependencies,
    })
}

fn names_code(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_prose = path
        .extension()
        .is_some_and(|ext| PROSE.iter().any(|prose| ext.eq_ignore_ascii_case(prose)));
    (!is_prose || name == "CMakeLists.txt")
        && !name.ends_with("ignore")
        && !NEVER_RUN.contains(&name.as_ref())
}

fn parts(path: &Path, body: &str) -> Parts {
    if path.ends_with("package.json")
        && let Ok(manifest) = serde_json::from_str::<Json>(body.trim_start_matches('\u{feff}'))
    {
        return manifest_parts(&manifest);
    }
    let commands = if is_script(path) {
        Vec::new()
    } else {
        let is_data = path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("json" | "toml")));
        commands(body.lines())
            .into_iter()
            .filter(|command| {
                runs(command, RUNNERS)
                    || command.contains(RULES)
                    || (!is_data && command.contains('*') && names_a_program(command))
            })
            .collect()
    };
    Parts {
        body: body.to_owned(),
        commands,
        globs: globs(path, body),
        ..Parts::default()
    }
}

fn commands<'l>(lines: impl Iterator<Item = &'l str>) -> Vec<String> {
    lines
        .filter(|line| line.len() <= LONGEST_COMMAND)
        .flat_map(|line| line.split([';', '|', '&']))
        .map(str::to_owned)
        .collect()
}

fn manifest_parts(manifest: &Json) -> Parts {
    let mut scripts = Vec::new();
    let mut others = Vec::new();
    for (key, value) in manifest.as_object().into_iter().flatten() {
        if matches!(key.as_str(), "scripts" | "lint-staged") {
            add_strings(value, &mut scripts);
        } else if !UNRELATED_KEYS.contains(&key.as_str()) {
            others.push(key.as_str());
            add_keys(value, &mut others);
            add_strings(value, &mut others);
        }
    }
    Parts {
        commands: commands(scripts.iter().copied()),
        body: scripts.join("\n"),
        exact: others.join("\n"),
        globs: Vec::new(),
        published: published(manifest),
    }
}

fn add_strings<'j>(value: &'j Json, out: &mut Vec<&'j str>) {
    match value {
        Json::String(text) => out.push(text),
        Json::Array(items) => items.iter().for_each(|item| add_strings(item, out)),
        Json::Object(map) => map.values().for_each(|item| add_strings(item, out)),
        _ => {}
    }
}

fn add_keys<'j>(value: &'j Json, out: &mut Vec<&'j str>) {
    match value {
        Json::Array(items) => items.iter().for_each(|item| add_keys(item, out)),
        Json::Object(map) => map.iter().for_each(|(key, item)| {
            out.push(key);
            add_keys(item, out);
        }),
        _ => {}
    }
}

fn globs(path: &Path, body: &str) -> Vec<String> {
    static QUOTED: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"["'`]([^"'`\s!]*\*[^"'`\s]*)["'`]"#).ok());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_builder = BUILDERS.iter().any(|start| name.starts_with(start));
    let is_config = is_script(path)
        || path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("json" | "toml")));
    let is_checker = CHECKERS.iter().any(|start| name.starts_with(start));
    let covers = COVERERS.iter().any(|start| name.starts_with(start));
    let loads_all = is_builder || (is_script(path) && !covers);
    let Some(quoted) = QUOTED.as_ref().filter(|_| is_config && !is_checker) else {
        return Vec::new();
    };
    quoted
        .captures_iter(body)
        .filter_map(|found| found.get(1))
        .map(|glob| glob.as_str().to_owned())
        .filter(|glob| {
            glob.contains('/') && (loads_all || RUN_BY_NAME.iter().any(|word| glob.contains(word)))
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
        .map(|entry| entry.trim_start_matches("./").trim_matches('/'))
        .filter(|entry| !entry.is_empty() && !entry.starts_with('!'))
        .flat_map(|entry| [entry.to_owned(), format!("{entry}/**")])
        .collect()
}

fn names_a_program(command: &str) -> bool {
    words(command).any(|word| {
        !word.contains('*') && !word.ends_with(':') && word.starts_with(char::is_alphabetic)
    })
}

fn runs(command: &str, programs: &[&str]) -> bool {
    words(command).any(|word| {
        let name = word.rsplit('/').next().unwrap_or(word);
        programs.contains(&name)
    })
}

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|char: char| {
        char.is_whitespace() || matches!(char, '"' | '\'' | '`' | '(' | ')' | '=' | ',')
    })
    .filter(|word| !word.is_empty())
}

fn identifiers(text: &str) -> impl Iterator<Item = &str> {
    text.split(|char: char| !(char.is_alphanumeric() || char == '_' || char == '$'))
        .filter(|word| !word.is_empty())
}

fn is_token_char(char: char) -> bool {
    char.is_alphanumeric() || matches!(char, '_' | '.' | '-' | '/' | '@' | '+' | '~' | '$' | '#')
}

fn search(
    top: &Path,
    path: &Path,
    parts: &Parts,
    index: &Index<'_>,
    is_unused: bool,
) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let folder = path.parent().unwrap_or(top);
    let mut found = BTreeSet::new();
    let is_code = is_script(path);
    let loads = is_code
        && (loads_by_name(&parts.body)
            || ["autoload", "readdir"]
                .iter()
                .any(|word| parts.body.contains(word)));
    for (text, is_exact) in [(&parts.body, false), (&parts.exact, true)] {
        let mut seen: HashSet<(&str, bool)> = HashSet::new();
        let mut odd: BTreeSet<usize> = BTreeSet::new();
        for raw in text.split_inclusive(|char: char| !is_token_char(char)) {
            let token = raw.trim_end_matches(|char| !is_token_char(char));
            let end = raw.get(token.len()..).unwrap_or_default();
            let token = token.trim_end_matches('.');
            let is_quoted = matches!(end, "\"" | "'" | "`");
            let is_open = token.contains("/$")
                || (token.ends_with('/')
                    && (matches!(end, "%" | "{" | "<") || (is_code && is_quoted)));
            let is_folder = is_open || (loads && is_quoted);
            if token.is_empty() || !seen.insert((token, is_folder)) {
                continue;
            }
            if !index.odd.is_empty() {
                let last = token.rsplit('/').next().unwrap_or(token).to_lowercase();
                odd.extend(index.odd.get(last.as_str()).into_iter().flatten());
            }
            add_named(
                top,
                folder,
                token,
                (is_exact, is_exact || is_code),
                index,
                &mut found,
            );
            if is_folder {
                add_folder(token, false, index, &mut found);
            }
        }
        if !odd.is_empty() {
            let lower = text.to_lowercase().replace("\\ ", " ");
            found.extend(odd.into_iter().filter(|at| {
                let name = index.targets.get(*at).and_then(|t| t.parts.last());
                name.is_some_and(|name| lower.contains(name.as_str()))
            }));
        }
    }
    let mut known = HashSet::new();
    for command in parts.commands.iter().filter(|line| known.insert(*line)) {
        add_arguments(command, index, &mut found);
    }
    for glob in &parts.globs {
        add_matches(glob, index, &mut found);
    }
    if !parts.published.is_empty() {
        let start = rel_path(top, folder).to_lowercase();
        add_published(&start, &parts.published, index, &mut found);
    }
    found.retain(|at| index.targets.get(*at).is_none_or(|t| t.path != path));
    let only_quoted = is_code && !is_unused && !is_config(path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let own = name.trim_start_matches('.').to_lowercase();
    let dependencies = index
        .dependencies
        .iter()
        .enumerate()
        .filter(|(_, dependency)| {
            let tool = dependency.package.split('-').next().unwrap_or_default();
            (is_config(path) && own.starts_with(tool))
                || dependency
                    .types_of
                    .as_ref()
                    .is_some_and(|name| is_unused && has(&parts.body, name, true))
                || dependency.aliases.iter().any(|alias| {
                    [&parts.body, &parts.exact]
                        .iter()
                        .any(|text| has(text, alias, only_quoted))
                })
        })
        .map(|(at, _)| at)
        .collect();
    (found, dependencies)
}

fn has(text: &str, package: &str, only_quoted: bool) -> bool {
    text.match_indices(package).any(|(at, _)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + package.len()..)
            .and_then(|text| text.chars().next());
        let quote = |char| matches!(char, '"' | '\'' | '`');
        if only_quoted {
            return before.is_some_and(quote) && after.is_some_and(|c| quote(c) || c == '/');
        }
        let is_installed = text
            .get(..at)
            .is_some_and(|text| text.ends_with("node_modules/") || text.ends_with(".bin/"));
        (is_installed
            || before.is_none_or(|c| c.is_whitespace() || quote(c) || "=[(,:".contains(c)))
            && after.is_none_or(|c| c.is_whitespace() || quote(c) || "/@,;:)]".contains(c))
    })
}

fn loads_by_name(text: &str) -> bool {
    ["require(", "import("].iter().any(|load| {
        text.match_indices(load).any(|(at, _)| {
            let argument = text.get(at + load.len()..).unwrap_or_default();
            !argument.trim_start().starts_with(['"', '\''])
        })
    })
}

fn add_named(
    top: &Path,
    folder: &Path,
    token: &str,
    (is_exact, is_strict): (bool, bool),
    index: &Index<'_>,
    found: &mut BTreeSet<usize>,
) {
    if token.starts_with("//") {
        return;
    }
    let lower = token.trim_end_matches('/').to_lowercase();
    let last = lower.rsplit('/').next().unwrap_or(&lower);
    let has_folder = lower.contains('/') || lower.starts_with(['#', '~']);
    let bare = last.trim_start_matches(['#', '~']);
    let is_built = bare
        .rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "js" | "mjs" | "cjs"));
    let by_name = index.names.get(last).into_iter().flatten();
    let by_stem = [bare, stem(bare)]
        .into_iter()
        .filter(|name| has_folder && !name.is_empty())
        .filter_map(|name| index.stems.get(name))
        .flatten();
    let candidates: BTreeSet<usize> = by_name
        .chain(by_stem)
        .copied()
        .filter(|at| index.targets.get(*at).is_some_and(Target::is_open))
        .collect();
    if candidates.is_empty() {
        return;
    }
    if (has_folder || is_exact)
        && let Some(real) = resolved(top, folder, token)
    {
        let real = rel_path(top, &real).to_lowercase();
        let tail = format!("/{}", lower.trim_start_matches("./"));
        let same = |at: &usize| {
            index.targets.get(*at).is_some_and(|target| {
                target.lower == real || (!is_strict && target.lower.ends_with(&tail))
            })
        };
        found.extend(candidates.into_iter().filter(same));
        return;
    }
    let steps: Vec<&str> = lower.split('/').collect();
    let above = steps.iter().rev().nth(1).copied().unwrap_or_default();
    let is_open = is_built || lower.starts_with(['.', '/', '~', '#', '$', '@']);
    found.extend(candidates.into_iter().filter(|at| {
        index.targets.get(*at).is_some_and(|target| {
            is_open
                || target.parts.last().is_some_and(|name| name == last)
                || target.parts.iter().rev().take(3).any(|part| part == above)
        })
    }));
}

fn resolved(top: &Path, folder: &Path, token: &str) -> Option<PathBuf> {
    let token = token.trim_end_matches('/');
    let is_relative = token.starts_with("./") || token.starts_with("../");
    let above = folder
        .ancestors()
        .take_while(|above| above.starts_with(top));
    let bases: Vec<&Path> = if is_relative {
        vec![folder, top]
    } else if token.starts_with('/') {
        Vec::new()
    } else {
        above.collect()
    };
    bases
        .into_iter()
        .map(|base| PathBuf::from(super::super::glob::absolute(base, token)))
        .find_map(|path| existing(&path))
}

fn existing(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let shown = path.to_string_lossy();
    let bare = shown.strip_suffix(".js").unwrap_or(&shown);
    let with = |start: &str| {
        EXTENSIONS
            .iter()
            .map(|ext| PathBuf::from(format!("{start}.{ext}")))
            .find(|path| path.is_file())
    };
    with(bare).or_else(|| {
        path.is_dir()
            .then(|| with(&format!("{shown}/index")))
            .flatten()
    })
}

fn is_test(target: &Target) -> bool {
    let name = target.parts.last().map_or("", String::as_str);
    ["test", "spec", ".cy."]
        .iter()
        .any(|word| name.contains(word))
        || target.parts.iter().any(|part| part == "__tests__")
}

fn add_folder(token: &str, only_tests: bool, index: &Index<'_>, found: &mut BTreeSet<usize>) {
    let lower = token.to_lowercase();
    let steps: Vec<&str> = lower
        .split('/')
        .take_while(|step| !step.starts_with('$'))
        .filter(|step| !step.is_empty() && !step.starts_with(['.', '~', '@', '#']))
        .collect();
    let Some(own) = steps.last() else {
        return;
    };
    for folder in index.folders.get(own).into_iter().flatten() {
        let tail = folder.iter().rev().zip(steps.iter().rev());
        if tail.clone().all(|(part, step)| part == step) {
            found.extend(numbered(index).filter_map(|(at, target)| {
                (target.parts.starts_with(folder) && (!only_tests || is_test(target))).then_some(at)
            }));
        }
    }
}

fn numbered<'t>(index: &Index<'t>) -> impl Iterator<Item = (usize, &'t Target)> + use<'t> {
    let targets = index.targets.iter().enumerate();
    targets.filter(|(_, target)| target.is_open())
}

fn add_arguments(command: &str, index: &Index<'_>, found: &mut BTreeSet<usize>) {
    let has_runner = runs(command, RUNNERS);
    let is_checker = !has_runner && runs(command, NOT_RUN);
    let only_tests = runs(command, TEST_RUNNERS);
    let mut previous = "";
    for word in words(command) {
        let takes_folder = previous == RULES;
        previous = word;
        if word.contains('*') && !word.starts_with('!') && !is_checker {
            add_matches(word, index, found);
        } else if has_runner || takes_folder {
            add_folder(word, only_tests && !takes_folder, index, found);
        }
    }
}

fn anchored(pattern: &str) -> Option<Glob> {
    let mut rest = pattern;
    while let Some(inner) = ["./", "../", "/"]
        .iter()
        .find_map(|start| rest.strip_prefix(start))
    {
        rest = inner;
    }
    let is_glob = |char| is_token_char(char) || "*?[]{},".contains(char);
    (rest.contains(['/', '.'])
        && rest.chars().all(is_glob)
        && rest.chars().any(char::is_alphabetic))
    .then(|| compile(&rest.to_lowercase()))
    .flatten()
}

fn add_matches(pattern: &str, index: &Index<'_>, found: &mut BTreeSet<usize>) {
    let Some(glob) = anchored(pattern) else {
        return;
    };
    found.extend(numbered(index).filter_map(|(at, target)| {
        let starts = target.lower.match_indices('/').map(|(at, _)| at + 1);
        std::iter::once(0)
            .chain(starts)
            .filter_map(|start| target.lower.get(start..))
            .any(|tail| glob.is_match(tail))
            .then_some(at)
    }));
}

fn add_published(start: &str, patterns: &[String], index: &Index<'_>, found: &mut BTreeSet<usize>) {
    let globs: Vec<Glob> = patterns
        .iter()
        .filter_map(|pattern| compile(&pattern.to_lowercase()))
        .collect();
    found.extend(numbered(index).filter_map(|(at, target)| {
        let inside = target.lower.strip_prefix(start)?.trim_start_matches('/');
        globs.iter().any(|glob| glob.is_match(inside)).then_some(at)
    }));
}
