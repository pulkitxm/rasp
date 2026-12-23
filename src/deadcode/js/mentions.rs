use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use regex::Regex;
use serde_json::Value as Json;

use super::super::glob::{Glob, compile};
use super::fix::{Plan, Removal};
use super::loaded;
use super::{is_script, rel_path};
use crate::skipped::is_excluded;

const BATCH: usize = 256;
const LOOKS_AT: &[&str] = &[
    "--collectCoverageFrom",
    "--exclude",
    "--ignore",
    "--include",
    "--watch",
    "-w",
];
const INJECTED: &[&str] = &[
    "@babel/runtime",
    "@babel/runtime-corejs2",
    "@babel/runtime-corejs3",
    "@swc/helpers",
    "core-js",
    "core-js-pure",
    "regenerator-runtime",
    "tslib",
];
const LONGEST_COMMAND: usize = 4096;
const NEAR: usize = 200;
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
    "lab",
    "mocha",
    "nightwatch",
    "playwright",
    "pta",
    "qunit",
    "tap",
    "tape",
    "testcafe",
    "uvu",
    "vitest",
    "zora",
];
const RUN_TEST_BY_DEFAULT: &[&str] = &["lab", "qunit"];
const TEST_FOLDERS: &[&str] = &["__tests__", "e2e", "spec", "specs", "test", "tests"];
const SOURCE_FOLDERS: &[&str] = &["app", "dist", "lib", "packages", "source", "src"];
const READ_BY_NAME: &[&str] = &[
    "Jakefile",
    "instrumentation",
    "knexfile",
    "newrelic",
    "nightwatch",
    "setupProxy",
    "setupTests",
    "webpack",
];
const FILLED_FOLDERS: &[&str] = &[
    "__mocks__",
    "__tests__",
    "_data",
    "config",
    "cypress",
    "e2e",
    "javascripts",
    "migrations",
    "packs",
    "seeders",
    "seeds",
    "spec",
    "specs",
    "test",
    "tests",
];
const FRAMEWORKS: &[&str] = &[
    "@adonisjs/core",
    "@midwayjs/core",
    "@strapi/strapi",
    "egg",
    "sails",
    "strapi",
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
    "codegen.",
    "dependabot.",
    "jest.",
    "nyc.",
    "playwright.",
    "postcss.",
    "tailwind.",
    "vitest.",
];
const WHOLE: &[&str] = &["* as ", "export *", "import(", "require("];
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
    pub(crate) unsure: Vec<(String, PathBuf)>,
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

struct Index<'t> {
    targets: &'t [Target],
    names: HashMap<&'t str, Vec<usize>>,
    stems: HashMap<&'t str, Vec<usize>>,
    folders: HashMap<&'t str, BTreeSet<&'t [String]>>,
    odd: HashMap<&'t str, Vec<usize>>,
    dependencies: &'t [Dependency],
    top: &'t Path,
    exporters: BTreeSet<usize>,
    tags: HashMap<String, Vec<usize>>,
    analyzed: BTreeSet<PathBuf>,
    packages: BTreeSet<String>,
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
    result.unsure = std::mem::take(&mut plan.unsure)
        .into_iter()
        .map(|(_, name, path)| (name, path))
        .collect();
    if !removes_files {
        plan.files.clear();
    }
    if plan.unused.is_empty() && plan.exports.is_empty() && plan.dependencies.is_empty() {
        return result;
    }
    let top = root
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(root);
    let mut frameworks = HashMap::new();
    let (apart, removable) =
        std::mem::take(&mut plan.files)
            .into_iter()
            .partition(|path: &PathBuf| {
                is_config(top, path)
                    || is_excluded(path)
                    || is_filled(top, path)
                    || is_deployed(top, path)
                    || has_framework(top, path, &mut frameworks)
            });
    plan.files = removable;
    result.apart = apart;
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
    let mut index = index(top, &targets, &dependencies);
    let exporting: HashSet<&PathBuf> = plan.exports.iter().map(|removal| &removal.path).collect();
    index.exporters = numbered(&index)
        .filter(|(_, target)| exporting.contains(&target.path))
        .map(|(at, _)| at)
        .collect();
    index.packages = package_names(top, plan.exports.iter().map(|removal| &removal.path));
    index.analyzed = std::mem::take(&mut plan.analyzed);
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
                body.is_some_and(|body| every || WHOLE.iter().any(|word| body.contains(word)))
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
    let needed: BTreeMap<String, PathBuf> = needed_dependencies(plan, &dependencies, &staying)
        .into_iter()
        .map(|(name, path)| (name.to_owned(), path.clone()))
        .collect();
    plan.dependencies
        .retain(|(_, _, name)| !needed.contains_key(name));
    result.dependencies = needed.into_iter().collect();
    result
}

fn needed_dependencies<'d>(
    plan: &'d Plan,
    dependencies: &'d [Dependency],
    staying: &[&'d Text],
) -> BTreeMap<&'d str, &'d PathBuf> {
    let mut needed: BTreeMap<&str, &PathBuf> = BTreeMap::new();
    for text in staying {
        let names = text
            .dependencies
            .iter()
            .filter_map(|at| dependencies.get(*at));
        for dependency in names {
            _ = needed.entry(&dependency.package).or_insert(&text.path);
        }
    }
    for (manifest, _, name) in &plan.dependencies {
        let is_going = |name: &str| plan.dependencies.iter().any(|(_, _, other)| other == name);
        let types_of = name
            .strip_prefix("@types/")
            .map(|name| match name.split_once("__") {
                Some((scope, name)) => format!("@{scope}/{name}"),
                None => name.to_owned(),
            });
        let is_global = |name: String| !is_going(&name) && !has_dependency(manifest, &name);
        if INJECTED.contains(&name.as_str()) || types_of.is_some_and(is_global) {
            _ = needed.entry(name).or_insert(manifest);
        }
    }
    loop {
        let more: Vec<(&str, &PathBuf)> = dependencies
            .iter()
            .map(|dependency| dependency.package.as_str())
            .filter(|name| !needed.contains_key(name))
            .filter_map(|name| {
                let hosts = plan.hosts.get(name)?;
                let is_used = |host: &&String| {
                    !dependencies
                        .iter()
                        .any(|dependency| dependency.package == **host)
                };
                let place = hosts
                    .iter()
                    .find_map(|host| needed.get(host.as_str()).copied())
                    .or_else(|| {
                        let (manifest, _, _) = plan
                            .dependencies
                            .iter()
                            .find(|(_, _, dependency)| dependency == name)?;
                        hosts.iter().any(|host| is_used(&host)).then_some(manifest)
                    })?;
                Some((name, place))
            })
            .collect();
        if more.is_empty() {
            break;
        }
        needed.extend(more);
    }
    needed
}

fn has_dependency(manifest: &Path, name: &str) -> bool {
    let manifest = crate::engine::read_text(manifest)
        .ok()
        .and_then(|text| serde_json::from_str::<Json>(&text).ok());
    manifest.is_some_and(|manifest| {
        [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ]
        .iter()
        .any(|section| {
            manifest
                .get(section)
                .is_some_and(|all| all.get(name).is_some())
        })
    })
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

fn package_names<'p>(top: &Path, paths: impl Iterator<Item = &'p PathBuf>) -> BTreeSet<String> {
    let folders: BTreeSet<&Path> = paths
        .flat_map(|path| {
            let above = path.ancestors().skip(1);
            above.take_while(|folder| folder.starts_with(top))
        })
        .collect();
    folders
        .into_iter()
        .filter_map(|folder| crate::engine::read_text(folder.join("package.json")).ok())
        .filter_map(|text| serde_json::from_str::<Json>(&text).ok())
        .filter_map(|manifest| manifest.get("name")?.as_str().map(str::to_owned))
        .filter(|name| name.len() > 2)
        .collect()
}

fn is_test_name(name: &str) -> bool {
    [
        ".cy.", ".spec.", ".test.", "-spec.", "-test.", "_spec.", "_test.",
    ]
    .iter()
    .any(|word| name.contains(word))
}

fn is_deployed(top: &Path, path: &Path) -> bool {
    let folder = path.parent().unwrap_or(top);
    folder.join("function.json").is_file()
        || path
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(top))
            .any(|folder| {
                (folder.join("package.json").is_file() || folder.join("vercel.json").is_file())
                    && ["api", "functions", "netlify", "supabase/functions"]
                        .iter()
                        .any(|name| path.starts_with(folder.join(name)))
            })
}

fn is_filled(top: &Path, path: &Path) -> bool {
    let rel = rel_path(top, path);
    let folders = rel.rsplit_once('/').map_or("", |(folders, _)| folders);
    folders
        .split('/')
        .any(|step| FILLED_FOLDERS.contains(&step))
        || format!("/{folders}/").contains("/app/javascript/")
}

fn has_framework(top: &Path, path: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
    let folders = path.ancestors().skip(1);
    folders
        .take_while(|folder| folder.starts_with(top))
        .any(|folder| {
            *known.entry(folder.to_path_buf()).or_insert_with(|| {
                let manifest = crate::engine::read_text(folder.join("package.json"))
                    .ok()
                    .and_then(|text| serde_json::from_str::<Json>(&text).ok());
                manifest
                    .as_ref()
                    .and_then(|manifest| manifest.get("dependencies"))
                    .and_then(Json::as_object)
                    .is_some_and(|all| FRAMEWORKS.iter().any(|name| all.contains_key(*name)))
            })
        })
}

fn is_config(top: &Path, path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    rel_path(top, path)
        .split('/')
        .any(|step| step.starts_with('.') && step != "..")
        || is_test_name(&name)
        || stem(&name).to_lowercase().ends_with("config")
        || name.contains("config-")
        || READ_BY_NAME.contains(&name.split('.').next().unwrap_or_default())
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

pub(super) fn stem(name: &str) -> &str {
    let name = name.strip_suffix(".d.ts").unwrap_or(name);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| if stem.is_empty() { name } else { stem })
}

fn index<'t>(top: &'t Path, targets: &'t [Target], dependencies: &'t [Dependency]) -> Index<'t> {
    let mut index = Index {
        targets,
        dependencies,
        top,
        names: HashMap::new(),
        stems: HashMap::new(),
        folders: HashMap::new(),
        odd: HashMap::new(),
        exporters: BTreeSet::new(),
        tags: HashMap::new(),
        analyzed: BTreeSet::new(),
        packages: BTreeSet::new(),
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
        if super::parse::is_component(&target.path) {
            let tag = loaded::tag_name(stem(name));
            index.tags.entry(tag).or_default().push(at);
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
    let mut found: Vec<Text> = Vec::new();
    let mut files: BTreeSet<PathBuf> = ignore::WalkBuilder::new(top)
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
            if entry.path_is_symlink() {
                found.extend(link(top, entry.path(), index));
            }
            entry
                .file_type()
                .is_some_and(crate::engine::is_regular_file)
        })
        .map(ignore::DirEntry::into_path)
        .filter(|path| names_code(path))
        .collect();
    let ignored = [
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
    ];
    let ignored = crate::hooks::git::output(top, &ignored).unwrap_or_default();
    files.extend(
        String::from_utf8_lossy(&ignored)
            .split('\0')
            .filter(|name| !name.is_empty() && !name.contains("node_modules/"))
            .map(|name| top.join(name))
            .filter(|path| path.is_file() && names_code(path)),
    );
    let mut files: Vec<PathBuf> = files.into_iter().collect();
    files.sort_by_cached_key(|path| unused.contains(path));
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

fn link(top: &Path, path: &Path, index: &Index<'_>) -> Option<Text> {
    let place = std::fs::read_link(path).ok()?;
    let place = place.to_string_lossy().replace('\\', "/");
    let real = super::super::glob::absolute(path.parent().unwrap_or(top), &place);
    let named: BTreeSet<usize> = numbered(index)
        .filter(|(_, target)| target.path.starts_with(&real))
        .map(|(at, _)| at)
        .collect();
    (!named.is_empty()).then(|| Text {
        path: path.to_path_buf(),
        body: Some("export *".to_owned()),
        named,
        dependencies: BTreeSet::new(),
    })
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
    let is_apart = is_unused || !index.analyzed.contains(path);
    let imports = !named.is_disjoint(&index.exporters)
        || (is_code
            && index
                .packages
                .iter()
                .any(|name| body.contains(name.as_str())));
    Some(Text {
        body: (is_unused || (is_apart && imports)).then_some(body),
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
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_checker = CHECKERS.iter().any(|start| name.starts_with(start));
    let commands = if is_script(path) || is_checker {
        Vec::new()
    } else {
        let is_data = path.extension().is_some_and(|ext| {
            matches!(
                ext.to_str(),
                Some("cfg" | "ini" | "json" | "properties" | "toml")
            )
        });
        commands(body.lines())
            .into_iter()
            .filter(|command| {
                runs(command, RUNNERS)
                    || command.contains(RULES)
                    || (!is_data
                        && command.contains('*')
                        && !only_lists(command)
                        && names_a_program(command))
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
    let covers = COVERERS.iter().any(|start| name.starts_with(start))
        || name.contains(".config.")
        || name.starts_with('.');
    let loads_all = is_builder || (is_script(path) && !covers);
    if path.iter().any(|step| step == ".github") {
        return Vec::new();
    }
    let Some(quoted) = QUOTED.as_ref().filter(|_| is_config && !is_checker) else {
        return Vec::new();
    };
    quoted
        .captures_iter(body)
        .filter_map(|found| found.get(1))
        .map(|glob| without_values(glob.as_str()))
        .filter(|glob| {
            glob.contains('/') && (loads_all || RUN_BY_NAME.iter().any(|word| glob.contains(word)))
        })
        .collect()
}

fn without_values(glob: &str) -> String {
    static VALUE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\$\{[^{}]*\}").ok());
    let Some(value) = VALUE.as_ref() else {
        return glob.to_owned();
    };
    let start = value.find(glob).filter(|found| found.start() == 0);
    let rest = start
        .and_then(|found| glob.get(found.end()..))
        .unwrap_or(glob);
    value
        .replace_all(rest, "*")
        .trim_start_matches('/')
        .to_owned()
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

fn only_lists(command: &str) -> bool {
    command.trim_start().starts_with('#')
        || [": [", "hashFiles(", "$(wildcard "]
            .iter()
            .any(|word| command.contains(word))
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
    let loads = is_code && loaded::loads_folders(&parts.body);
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
    add_loaded(path, &parts.body, loads, index, &mut found);
    let mut known = HashSet::new();
    for command in parts.commands.iter().filter(|line| known.insert(*line)) {
        add_arguments(command, index, &mut found);
    }
    let is_builder = is_code && is_builder(path);
    let mut seen = HashSet::new();
    for glob in parts.globs.iter().filter(|glob| seen.insert(*glob)) {
        let within = (is_code && !is_builder && has_no_folder(glob)).then_some(folder);
        add_matches(glob, within, index, &mut found);
    }
    if !parts.published.is_empty() {
        let start = rel_path(top, folder).to_lowercase();
        add_published(&start, &parts.published, index, &mut found);
    }
    found.retain(|at| index.targets.get(*at).is_none_or(|t| t.path != path));
    let only_quoted = is_code && !is_unused && !is_config(top, path);
    let rel = rel_path(top, path).to_lowercase();
    let own: Vec<&str> = rel
        .split('/')
        .enumerate()
        .filter(|(at, step)| step.starts_with('.') || *at == rel.matches('/').count())
        .map(|(_, step)| step.trim_start_matches('.'))
        .collect();
    let is_config = is_config(top, path);
    let dependencies = index
        .dependencies
        .iter()
        .enumerate()
        .filter(|(_, dependency)| {
            let package = dependency.package.trim_start_matches('@');
            let tool = package.split(['-', '/']).next().unwrap_or_default();
            (is_config && tool.len() > 2 && own.iter().any(|name| name.starts_with(tool)))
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
            let is_alone = |c: char| quote(c) || c.is_whitespace();
            return before.is_some_and(is_alone)
                && after.is_some_and(|c| is_alone(c) || c == '/')
                && (before.is_some_and(quote) && after.is_some_and(|c| quote(c) || c == '/')
                    || is_run(text, at));
        }
        let is_installed = text
            .get(..at)
            .is_some_and(|text| text.ends_with("node_modules/") || text.ends_with(".bin/"));
        (is_installed
            || before.is_none_or(|c| c.is_whitespace() || quote(c) || "=[({|,;:~".contains(c)))
            && after.is_none_or(|c| c.is_whitespace() || quote(c) || "/@,;:|)]}".contains(c))
    })
}

fn is_run(text: &str, at: usize) -> bool {
    let before = text.get(..at).unwrap_or_default();
    let near = before.floor_char_boundary(before.len().saturating_sub(NEAR));
    let before = before.get(near..).unwrap_or_default();
    let line = before.rsplit('\n').next().unwrap_or_default();
    ["exec", "spawn", "npx ", "$`", "run("]
        .iter()
        .any(|word| line.contains(word))
}

fn is_builder(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    BUILDERS.iter().any(|start| name.starts_with(start))
}

fn has_no_folder(glob: &str) -> bool {
    let mut steps: Vec<&str> = glob.split('/').collect();
    _ = steps.pop();
    !steps
        .iter()
        .any(|step| !step.contains('*') && step.contains(char::is_alphanumeric))
}

fn add_loaded(
    path: &Path,
    body: &str,
    loads: bool,
    index: &Index<'_>,
    found: &mut BTreeSet<usize>,
) {
    let is_code = is_script(path) || body.contains("module.exports");
    let from = path.parent().unwrap_or(index.top);
    for name in loaded::stems(body, is_code) {
        add_stem(&name, index, found);
    }
    for name in loaded::assets(body) {
        add_stem(stem(name), index, found);
    }
    if is_script(path) && !index.analyzed.contains(path) {
        for name in loaded::imports(body) {
            add_stem(name, index, found);
        }
    }
    if !index.tags.is_empty() {
        let targets = loaded::tags(body).into_iter();
        found.extend(targets.filter_map(|tag| index.tags.get(&tag)).flatten());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_checker = CHECKERS
        .iter()
        .chain(COVERERS)
        .any(|start| name.starts_with(start));
    if is_checker {
        return;
    }
    let is_builder = is_builder(path) || name.contains(".config.");
    let is_config = is_config(index.top, path);
    let is_known = |name: &str| {
        let last = name
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(name);
        index.folders.contains_key(last.to_lowercase().as_str())
            && (loads || !SOURCE_FOLDERS.contains(&last))
    };
    let mut folders: BTreeSet<PathBuf> = BTreeSet::new();
    let mut add = |name: &str| {
        if is_known(name) {
            folders.extend(loaded::folder(index.top, from, name));
        }
    };
    for name in loaded::loaded_folders(body, is_code) {
        add(name);
    }
    if !is_code {
        add_folders(&folders, index, found);
        return;
    }
    for start in loaded::prefixes(body) {
        let start = start
            .rsplit_once('/')
            .map_or(("", start), |(folder, name)| (folder, name));
        let folder = PathBuf::from(super::super::glob::absolute(from, start.0));
        found.extend(
            numbered(index)
                .filter(|(_, target)| {
                    target
                        .path
                        .strip_prefix(&folder)
                        .is_ok_and(|rest| rest.to_string_lossy().starts_with(start.1))
                })
                .map(|(at, _)| at),
        );
    }
    for joined in loaded::joined(body) {
        if joined.is_open || !is_builder {
            add(&joined.path);
        }
        let start = if joined.is_here { "./" } else { "" };
        let token = format!("{start}{}", joined.path);
        add_named(index.top, from, &token, (false, true), index, found);
    }
    let walks = loads || body.contains("glob");
    for quoted in quoted(body) {
        let is_test = is_config && TEST_FOLDERS.contains(&quoted);
        let is_path = quoted.contains('/') && !is_builder;
        let has_index = || !loads && resolved(index.top, from, quoted).is_some();
        if (is_test || is_path || (walks && !is_builder)) && is_known(quoted) && !has_index() {
            add(quoted);
        }
    }
    if loads && loaded::loads_own_folder(body) {
        _ = folders.insert(from.to_path_buf());
    }
    add_folders(&folders, index, found);
}

fn add_folders(folders: &BTreeSet<PathBuf>, index: &Index<'_>, found: &mut BTreeSet<usize>) {
    for folder in folders {
        found.extend(
            numbered(index)
                .filter(|(_, target)| target.path.starts_with(folder))
                .map(|(at, _)| at),
        );
    }
}

fn quoted(body: &str) -> impl Iterator<Item = &str> {
    static FOLDER: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"["'`]([\w./@-]{2,200})["'`]"#).ok());
    let found = FOLDER.as_ref().into_iter();
    found
        .flat_map(move |regex| regex.captures_iter(body))
        .filter_map(|found| found.get(1))
        .map(|name| name.as_str())
}

fn add_stem(name: &str, index: &Index<'_>, found: &mut BTreeSet<usize>) {
    let lower = name.trim_start_matches("./").to_lowercase();
    let last = lower.rsplit('/').next().unwrap_or(&lower);
    let candidates = index.stems.get(last).into_iter().flatten();
    found.extend(candidates.copied().filter(|at| {
        index.targets.get(*at).is_some_and(|target| {
            let bare = stem(&target.lower);
            let bare = bare.strip_suffix("/index").unwrap_or(bare);
            target.is_open() && (bare == lower || bare.ends_with(&format!("/{lower}")))
        })
    }));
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
        .filter(|name| (has_folder || is_built) && !name.is_empty())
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
    let finds = words(command).next() == Some("find");
    if runs(command, RUN_TEST_BY_DEFAULT) {
        add_folder("test", false, index, found);
    }
    let mut previous = "";
    for word in words(command) {
        let takes_folder = previous == RULES;
        let (option, _) = word.split_once('=').unwrap_or((previous, ""));
        let only_looks = LOOKS_AT.contains(&option);
        previous = word;
        if only_looks {
            continue;
        }
        if word.contains('*') && !word.starts_with('!') && !is_checker {
            add_matches(word, None, index, found);
        } else if has_runner
            || takes_folder
            || (finds && !SOURCE_FOLDERS.contains(&word))
            || (!is_checker
                && word
                    .strip_suffix('/')
                    .is_some_and(|word| TEST_FOLDERS.contains(&word)))
        {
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

fn add_matches(
    pattern: &str,
    within: Option<&Path>,
    index: &Index<'_>,
    found: &mut BTreeSet<usize>,
) {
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
            .filter(|_| within.is_none_or(|folder| target.path.starts_with(folder)))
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
