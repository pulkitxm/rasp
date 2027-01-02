#![expect(
    clippy::excessive_nesting,
    reason = "AST, glob and graph walks mirror nested node shapes"
)]

mod alias;
mod bare;
mod binaries;
mod blocks;
mod build_settings;
mod builds;
pub(crate) mod config;
mod coverage;
pub(crate) mod depcheck;
mod exports;
pub(crate) mod fix;
pub(crate) mod held_back;
pub(crate) mod html;
mod named;
mod own;
mod pages;
pub(crate) mod parse;
pub(crate) mod plugins;
mod scripts;
mod tsconfig;

use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result};
use oxc_resolver::{ResolveError, ResolveOptions, Resolver, TsconfigDiscovery};
use rasp_grep::ignore::gitignore::Gitignore;
use rayon::prelude::*;
use serde_json::Value as Json;

pub(crate) use self::blocks::{chain_too_long, is_too_deep, with_room};
use self::config::{KnipConfig, Scope, matches_name};
use self::parse::{ExportKind, Import, ImportGlob, Module, ReExportKind, Role};
use self::plugins::Plugin;
use super::glob::{Patterns, absolute, base_dir, expression};
use super::report::{Issue, Kind, Position};
use crate::write::Seen;

const PLATFORMS: &[&str] = &["native", "ios", "android", "web", "windows", "macos"];

const DEFAULT_EXTENSIONS: &str = "{js,mjs,cjs,jsx,ts,tsx,mts,cts}";
const IGNORED_DEPENDENCIES: &[&str] = &["knip", "typescript"];
const RUNTIMES: &[&str] = &["node", "bun", "deno"];
const DEFINITELY_TYPED_IGNORED: &[&str] = &["node", "bun", "jest"];

#[derive(Debug, Clone, Default)]
#[expect(clippy::struct_excessive_bools, reason = "independent CLI flags")]
pub(crate) struct Options {
    pub(crate) config: Option<PathBuf>,
    pub(crate) production: bool,
    pub(crate) strict: bool,
    pub(crate) include_entry_exports: bool,
    pub(crate) workspace: Option<String>,
    pub(crate) include: Vec<String>,
    pub(crate) exclude: Vec<String>,
    pub(crate) only_dependencies: bool,
    pub(crate) only_exports: bool,
    pub(crate) only_files: bool,
    pub(crate) fix: bool,
    pub(crate) remove_files: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Analysis {
    pub(crate) issues: Vec<Issue>,
    pub(crate) fixes: fix::Plan,
    pub(crate) files: usize,
    pub(crate) workspaces: usize,
    pub(crate) has_workspace: bool,
    pub(crate) names: Vec<String>,
    pub(crate) unread: Vec<String>,
    pub(crate) looked_at: Vec<PathBuf>,
    pub(crate) manifests: Vec<PathBuf>,
    pub(crate) lost: Option<String>,
}

#[derive(Debug, Default)]
struct Ws {
    name: String,
    rel: String,
    dir: PathBuf,
    manifest: Json,
    manifest_text: String,
    deps: Vec<String>,
    dev: Vec<String>,
    peer: BTreeSet<String>,
    optional_peer: BTreeSet<String>,
    all: BTreeSet<String>,
    engines: BTreeSet<String>,
    private: bool,
    scope: Scope,
    plugins: Vec<Plugin>,
    ancestors: Vec<usize>,
    referenced: BTreeSet<String>,
    binaries: BTreeMap<String, BTreeSet<String>>,
    unnamed: BTreeSet<String>,
    held: bool,
    unjudged: BTreeSet<String>,
    hosts: BTreeMap<String, BTreeSet<String>>,
    has_types: BTreeSet<String>,
    optional: BTreeSet<String>,
    entry: Vec<Patterns>,
    dev_only: Patterns,
    project: Patterns,
    ignore: Patterns,
}

pub(crate) fn package_name(specifier: &str) -> Option<String> {
    let specifier = specifier.strip_prefix("npm:").unwrap_or(specifier);
    if specifier.is_empty()
        || specifier.starts_with(['.', '/', '#', '~', '$'])
        || specifier.contains(':')
    {
        return None;
    }
    let mut parts = specifier.split('/');
    let first = parts.next()?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
            && !s.starts_with('.')
    };
    if let Some(scope) = first.strip_prefix('@') {
        let name = parts.next()?;
        (valid(scope) && valid(name)).then(|| format!("@{scope}/{name}"))
    } else {
        valid(first).then(|| first.to_owned())
    }
}

fn types_package(name: &str) -> String {
    match name.strip_prefix('@').and_then(|s| s.split_once('/')) {
        Some((scope, rest)) => format!("@types/{scope}__{rest}"),
        None => format!("@types/{name}"),
    }
}

fn from_types_package(name: &str) -> Option<String> {
    let typed = name.strip_prefix("@types/")?;
    Some(match typed.split_once("__") {
        Some((scope, rest)) => format!("@{scope}/{rest}"),
        None => typed.to_owned(),
    })
}

fn is_builtin(specifier: &str) -> bool {
    if specifier.starts_with("node:") {
        return true;
    }
    let name = specifier.split('/').next().unwrap_or(specifier);
    NODE_BUILTINS.contains(&name)
}

const NODE_BUILTINS: &[&str] = &[
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

fn names(value: Option<&Json>) -> Vec<String> {
    value
        .and_then(Json::as_object)
        .map_or_default(|m| m.keys().cloned().collect())
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

impl Ws {
    fn shown(&self) -> String {
        let name = if self.name.is_empty() {
            &self.rel
        } else {
            &self.name
        };
        name.clone()
    }

    fn keeps(&self, dependency: &str) -> bool {
        self.unjudged.contains(dependency) || (self.held && self.unnamed.contains(dependency))
    }
}

fn find_manifest(start: &Path, root: &Path, package: &str) -> Option<Json> {
    let mut dir = Some(start);
    while let Some(current) = dir {
        let path = current
            .join("node_modules")
            .join(package)
            .join("package.json");
        if let Ok(text) = crate::deadcode::read_text(&path) {
            return serde_json::from_str(&text).ok();
        }
        if current == root {
            break;
        }
        dir = current.parent();
    }
    None
}

fn package_location(text: &str, section: &str, name: &str) -> Option<Position> {
    let key = format!("\"{section}\"");
    let start = text.find(&key)?;
    let open = start + text.get(start..)?.find('{')?;
    let mut depth = 0_usize;
    let mut end = open;
    for (index, ch) in text.get(open..)?.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = open + index;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = text.get(open..end)?;
    let needle = format!("\"{name}\"");
    let pos = open + body.find(&needle)? + 1;
    let before = text.get(..pos)?;
    let line = before.matches('\n').count() + 1;
    let col = pos - before.rfind('\n').map_or(0, |i| i + 1) + 1;
    Some(Position { line, col, pos })
}

fn value_strings(value: &Json, out: &mut Vec<String>) {
    match value {
        Json::String(text) => out.push(text.clone()),
        Json::Array(items) => {
            for item in items {
                value_strings(item, out);
            }
        }
        Json::Object(map) => {
            for item in map.values() {
                value_strings(item, out);
            }
        }
        _ => {}
    }
}

fn collect_strings(value: &Json, out: &mut Vec<String>) {
    match value {
        Json::String(s) => out.push(s.clone()),
        Json::Array(items) => items.iter().for_each(|v| collect_strings(v, out)),
        Json::Object(map) => {
            for (k, v) in map {
                out.push(k.clone());
                collect_strings(v, out);
            }
        }
        _ => {}
    }
}

fn manifest_entries(manifest: &Json) -> Vec<String> {
    let mut out = Vec::new();
    for key in [
        "main", "module", "browser", "source", "types", "typings", "svelte", "jsdelivr", "unpkg",
        "cdn",
    ] {
        if let Some(Json::String(s)) = manifest.get(key) {
            out.push(s.clone());
        }
    }
    match manifest.get("bin") {
        Some(Json::String(s)) => out.push(s.clone()),
        Some(Json::Object(map)) => {
            out.extend(map.values().filter_map(|v| v.as_str().map(str::to_owned)));
        }
        _ => {}
    }
    if let Some(exports) = manifest.get("exports") {
        value_strings(exports, &mut out);
    }
    out
}

fn source_candidates(dir: &Path, entry: &str) -> Vec<PathBuf> {
    let entry = entry.strip_prefix("./").unwrap_or(entry);
    let direct = PathBuf::from(absolute(dir, entry));
    if direct.is_file() {
        return vec![direct];
    }
    let mut out = Vec::new();
    for stem in source_stems(entry) {
        let file = absolute(dir, &format!("{stem}.ts"));
        let bare = file.strip_suffix("ts").unwrap_or(&file);
        for ext in ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"] {
            let path = PathBuf::from(format!("{bare}{ext}"));
            if path.is_file() {
                out.push(path);
                return out;
            }
        }
        let file = absolute(dir, &format!("{stem}/index.ts"));
        let bare = file.strip_suffix("ts").unwrap_or(&file);
        for ext in ["ts", "tsx", "js"] {
            let path = PathBuf::from(format!("{bare}{ext}"));
            if path.is_file() {
                out.push(path);
                return out;
            }
        }
    }
    out
}

fn front_of(dir: &Path) -> Option<PathBuf> {
    let manifest = crate::deadcode::read_text(dir.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Json>(&text).ok())
        .unwrap_or(Json::Null);
    let entries = manifest_entries(&manifest).into_iter();
    entries
        .chain(std::iter::once("src/index.ts".to_owned()))
        .find_map(|entry| source_candidates(dir, &entry).into_iter().next())
}

fn compiled_script(
    workspaces: &[Ws],
    layouts: &[exports::Layout],
    dir: &Path,
    file: &str,
) -> Option<PathBuf> {
    let path = PathBuf::from(absolute(dir, file));
    let (ws, layout) = workspaces
        .iter()
        .zip(layouts)
        .filter(|(ws, _)| path.starts_with(&ws.dir))
        .max_by_key(|(ws, _)| ws.dir.as_os_str().len())?;
    let source = layout.source_of(&rel_path(&ws.dir, &path))?;
    source_candidates(&ws.dir, &source).into_iter().next()
}

fn source_stems(entry: &str) -> Vec<String> {
    let stem = entry
        .trim_end_matches(".d.ts")
        .trim_end_matches(".d.mts")
        .trim_end_matches(".d.cts");
    let stem = [".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".jsx", ".tsx"]
        .iter()
        .find_map(|ext| stem.strip_suffix(ext))
        .unwrap_or(stem);
    let mut stems = vec![stem.to_owned()];
    for build in ["dist/", "build/", "lib/", "out/", "esm/", "cjs/"] {
        if let Some(rest) = stem.strip_prefix(build) {
            stems.push(format!("src/{rest}"));
            stems.push(rest.to_owned());
            stems.push(format!("src/lib/{rest}"));
            for sub in ["esm/", "cjs/", "src/", "types/"] {
                if let Some(rest) = rest.strip_prefix(sub) {
                    stems.push(format!("src/{rest}"));
                }
            }
        }
    }
    stems
}

#[derive(Debug, Clone)]
enum Target {
    File(usize),
    External { package: String, resolved: bool },
    Unresolved,
    Skip,
}

#[derive(Debug)]
struct Node {
    path: PathBuf,
    rel: String,
    ws: Option<usize>,
    module: Module,
    import_targets: Vec<Target>,
    reexport_targets: Vec<Target>,
}

#[derive(Debug, Default, Clone)]
struct Used {
    all: bool,
    namespace_all: bool,
    names: HashMap<String, Option<BTreeSet<String>>>,
    namespaces: BTreeSet<String>,
}

struct Graph<'r> {
    gitignores: Mutex<HashMap<PathBuf, Arc<Gitignore>>>,
    bare: bare::Bare,
    elsewhere: Mutex<HashSet<PathBuf>>,
    root: PathBuf,
    resolvers: [&'r Resolver; 2],
    paths: Vec<alias::Mapping>,
    mappings: Vec<alias::Mapping>,
    nodes: Vec<Node>,
    index: HashMap<PathBuf, usize>,
    folders: Folders,
    workspace_names: HashMap<String, usize>,
    workspace_paths: Vec<PathBuf>,
    fronts: Vec<OnceLock<Option<PathBuf>>>,
    string_files: HashSet<PathBuf>,
    layouts: Vec<exports::Layout>,
    twins: HashMap<PathBuf, BTreeSet<PathBuf>>,
    tells: bool,
}

impl std::fmt::Debug for Graph<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Graph")
            .field("nodes", &self.nodes.len())
            .finish_non_exhaustive()
    }
}

const RUNS_COMMANDS: [&str; 4] = ["gitHooks", "lint-staged", "nano-staged", "simple-git-hooks"];

fn is_typescript(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| matches!(extension, "ts" | "tsx" | "mts" | "cts"))
}

fn is_a_folder_above(specifier: &str) -> bool {
    specifier
        .split('/')
        .all(|part| matches!(part, "" | "." | ".."))
}

fn is_declaration(path: &Path) -> bool {
    let path = path.to_string_lossy();
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

fn script_beside(path: &Path, specifier: &str) -> Option<PathBuf> {
    let ext = Path::new(specifier).extension()?;
    let script = path.with_extension(ext);
    (is_script(&script) && script != path && script.is_file()).then_some(script)
}

fn declared_script(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    [
        (".d.ts", ["js", "jsx"]),
        (".d.mts", ["mjs", "js"]),
        (".d.cts", ["cjs", "js"]),
    ]
    .iter()
    .find_map(|(ext, scripts)| Some((text.strip_suffix(ext)?, scripts)))
    .and_then(|(stem, scripts)| {
        scripts
            .iter()
            .map(|ext| PathBuf::from(format!("{stem}.{ext}")))
            .find(|script| script.is_file())
    })
}

const fn quiet_import(names: Vec<parse::Binding>) -> Import {
    Import {
        specifier: String::new(),
        pos: 0,
        all: names.is_empty(),
        names,
        type_only: false,
        namespace: None,
    }
}

fn is_script(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| parse::SCRIPT_EXTENSIONS.contains(&e))
}

fn read_module(path: &Path, strings: bool, tells: bool) -> Module {
    if !is_script(path) {
        return Module::default();
    }
    let source = crate::engine::read_bytes(path)
        .and_then(|bytes| {
            String::from_utf8(bytes)
                .inspect_err(|error| {
                    if tells {
                        crate::skipped::unchecked(path, error);
                    }
                })
                .ok()
        })
        .unwrap_or_default();
    let module = parse::parse(path, &source, strings);
    if let Some(reason) = module.broken.as_ref().filter(|_| tells) {
        crate::skipped::unchecked(path, &format!("it does not parse: {reason}"));
    }
    module
}

const ASSET_EXTENSIONS: &[&str] = &[
    "avif", "css", "eot", "gif", "html", "ico", "jpeg", "jpg", "json", "less", "mp3", "otf", "png",
    "sass", "scss", "sh", "styl", "stylus", "svg", "ttf", "webp", "woff", "woff2", "yaml", "yml",
];

fn sanitize(specifier: &str) -> &str {
    if specifier.starts_with('/') {
        return specifier;
    }
    let start = specifier.trim_start_matches(['!', '-']);
    let skip = usize::from(start.starts_with('#'));
    let end = start
        .char_indices()
        .skip(skip)
        .find(|(_, c)| matches!(c, '!' | '?' | '#'))
        .map_or(start.len(), |(at, _)| at);
    start
        .get(..end)
        .filter(|clean| !clean.is_empty())
        .unwrap_or(specifier)
}

#[derive(Default)]
struct Folders {
    workspaces: Dirs,
    known: Mutex<HashMap<OsString, Option<usize>>>,
}

impl Folders {
    fn owner(&self, file: &Path) -> Option<usize> {
        let folder = file.parent()?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ws) = known.get(folder.as_os_str()) {
            return *ws;
        }
        let ws = self.workspaces.owner(folder);
        _ = known.insert(folder.as_os_str().to_owned(), ws);
        ws
    }
}

impl Graph<'_> {
    fn gitignore(&self, dir: &Path) -> Arc<Gitignore> {
        let mut known = self
            .gitignores
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(rules) = known.get(dir) {
            return Arc::clone(rules);
        }
        let rules = Arc::new(Gitignore::new(dir.join(".gitignore")).0);
        drop(known.insert(dir.to_path_buf(), Arc::clone(&rules)));
        rules
    }

    fn is_gitignored(&self, path: &Path) -> bool {
        path.ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(&self.root))
            .find_map(|dir| {
                let rules = self.gitignore(dir);
                let found = rules.matched_path_or_any_parents(path, false);
                (!found.is_none()).then(|| found.is_ignore())
            })
            .unwrap_or(false)
    }

    fn uses(&self, path: PathBuf) {
        let mut elsewhere = self
            .elsewhere
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        _ = elsewhere.insert(path);
    }

    fn expected_missing(&self, from: &Path, specifier: &str) -> bool {
        let ext = Path::new(specifier).extension().and_then(|e| e.to_str());
        if ext.is_some_and(|ext| ASSET_EXTENSIONS.contains(&ext)) {
            return true;
        }
        let dir = from.parent().unwrap_or(&self.root);
        let path = absolute(dir, specifier);
        let path = Path::new(&path);
        let twins = match ext {
            Some("js") => ["js", "ts", "tsx"].as_slice(),
            Some("jsx") => &["jsx", "tsx"],
            Some("mjs") => &["mjs", "mts"],
            Some("cjs") => &["cjs", "cts"],
            _ => &[],
        };
        self.is_gitignored(path)
            || twins
                .iter()
                .any(|ext| self.is_gitignored(&path.with_extension(ext)))
    }

    fn owner(&self, path: &Path) -> Option<usize> {
        self.folders.owner(path)
    }

    fn resolve(&self, from: &Path, specifier: &str) -> Result<PathBuf, bool> {
        let clean = sanitize(specifier);
        if clean != specifier
            && specifier.starts_with('.')
            && let Some(found) = from
                .parent()
                .map(|dir| dir.join(specifier))
                .filter(|path| path.is_file())
                .and_then(|path| dunce::canonicalize(path).ok())
        {
            return Ok(found);
        }
        self.bare
            .resolved(self.resolvers, from, clean, || self.look_up(from, clean))
    }

    fn look_up(&self, from: &Path, clean: &str) -> Result<PathBuf, bool> {
        for path in self.paths.iter().flat_map(|m| m.apply(from, clean)) {
            for resolver in self.resolvers {
                if let Ok(found) = resolver.resolve_file(from, &path) {
                    return Ok(found.into_path_buf());
                }
            }
        }
        let mut builtin = false;
        for resolver in self.resolvers {
            match resolver.resolve_file(from, clean) {
                Ok(resolution) => return Ok(resolution.into_path_buf()),
                Err(ResolveError::Builtin { .. }) => builtin = true,
                Err(ResolveError::Json(error)) => {
                    let reason = format!("it does not parse: {}", error.message);
                    crate::skipped::unchecked(&error.path, &reason);
                }
                Err(ResolveError::TsconfigLoadFailed { path, source }) => {
                    let reason = match *source {
                        ResolveError::Json(error) => error.message,
                        other => other.to_string(),
                    };
                    crate::skipped::unchecked(&path, &format!("it cannot be loaded: {reason}"));
                }
                Err(_) => {}
            }
        }
        if builtin {
            return Err(true);
        }
        for path in self.mappings.iter().flat_map(|m| m.apply(from, clean)) {
            if let Ok(found) = self.resolvers[1].resolve_file(from, &path) {
                return Ok(found.into_path_buf());
            }
        }
        if let Some(found) = PLATFORMS.iter().find_map(|platform| {
            self.resolvers.iter().find_map(|resolver| {
                resolver
                    .resolve_file(from, &format!("{clean}.{platform}"))
                    .ok()
            })
        }) {
            return Ok(found.into_path_buf());
        }
        if let Some(name) = package_name(clean)
            && let Some(ws) = self.workspace_names.get(&name)
            && let Some(dir) = self.workspace_paths.get(*ws)
        {
            let sub = clean
                .get(name.len()..)
                .unwrap_or("")
                .trim_start_matches('/');
            if sub.is_empty() {
                let front = self.fronts.get(*ws);
                if let Some(found) =
                    front.and_then(|front| front.get_or_init(|| front_of(dir)).as_ref())
                {
                    return Ok(found.clone());
                }
            } else if let Ok(found) = self.resolvers[1].resolve(dir, &format!("./{sub}")) {
                return Ok(found.into_path_buf());
            } else if let Some(found) = source_candidates(dir, sub)
                .into_iter()
                .next()
                .or_else(|| self.unmapped(clean))
            {
                return Ok(found);
            }
        }
        Err(false)
    }

    fn unmapped(&self, specifier: &str) -> Option<PathBuf> {
        let name = package_name(specifier)?;
        let dir = self
            .workspace_paths
            .get(*self.workspace_names.get(&name)?)?;
        let sub = specifier.get(name.len()..)?.strip_prefix('/')?;
        source_candidates(&dir.join("src"), sub).into_iter().next()
    }

    fn compiled_from(&self, path: &Path) -> Option<PathBuf> {
        let ws = self.owner(path)?;
        let dir = self.workspace_paths.get(ws)?;
        let source = self.layouts.get(ws)?.source_of(&rel_path(dir, path))?;
        let source = source_candidates(dir, &source).into_iter().next()?;
        self.is_gitignored(path).then_some(source)
    }

    fn twins(&self, file: &Path) -> Vec<PathBuf> {
        let named = self.twins.get(file).into_iter().flatten().cloned();
        declared_script(file).into_iter().chain(named).collect()
    }

    fn target(&self, from: &Path, specifier: &str) -> (Target, Option<PathBuf>) {
        if specifier.is_empty() {
            return (Target::Skip, None);
        }
        if let Some((scheme, _)) = specifier.split_once(':')
            && scheme != "node"
            && scheme != "npm"
            && !scheme.contains('/')
        {
            return (Target::Skip, None);
        }
        let resolved = self.resolve(from, specifier);
        let specifier = sanitize(specifier);
        match resolved {
            Ok(path) => {
                let in_modules = path.components().any(|c| c.as_os_str() == "node_modules");
                if !in_modules && path.starts_with(&self.root) {
                    let path = self.compiled_from(&path).unwrap_or(path);
                    if is_script(&path) {
                        return (Target::Skip, Some(path));
                    }
                    self.uses(path);
                    return (Target::Skip, None);
                }
                self.uses(path);
                package_name(specifier).map_or((Target::Skip, None), |package| {
                    (
                        Target::External {
                            package,
                            resolved: true,
                        },
                        None,
                    )
                })
            }
            Err(true) => (Target::Skip, None),
            Err(false) => {
                if is_builtin(specifier) {
                    return (Target::Skip, None);
                }
                match package_name(specifier) {
                    Some(package)
                        if !specifier.starts_with('@') || !specifier.starts_with("@/") =>
                    {
                        (
                            Target::External {
                                package,
                                resolved: false,
                            },
                            None,
                        )
                    }
                    None if specifier
                        .strip_prefix('@')
                        .is_some_and(|rest| rest.starts_with(char::is_alphanumeric)) =>
                    {
                        (
                            Target::External {
                                package: specifier.to_owned(),
                                resolved: false,
                            },
                            None,
                        )
                    }
                    _ if self.expected_missing(from, specifier) => (Target::Skip, None),
                    _ => (Target::Unresolved, None),
                }
            }
        }
    }

    fn globbed(&self, from: &Path, glob: &ImportGlob) -> Vec<PathBuf> {
        let Some(folder) = from.parent() else {
            return Vec::new();
        };
        let project = self
            .owner(from)
            .and_then(|ws| self.workspace_paths.get(ws))
            .unwrap_or(&self.root);
        let filter = glob.filter.as_deref().and_then(expression);
        let base = |mut pattern: &str| {
            let mut dir = if pattern.starts_with('/') {
                pattern = pattern.trim_start_matches('/');
                project.clone()
            } else {
                folder.to_path_buf()
            };
            loop {
                if let Some(rest) = pattern.strip_prefix("./") {
                    pattern = rest;
                } else if let Some(rest) = pattern.strip_prefix("../") {
                    pattern = rest;
                    _ = dir.pop();
                } else {
                    return (dir, pattern.to_owned());
                }
            }
        };
        let matched = |pattern: &str| {
            let (dir, pattern) = glob.folder.as_ref().map_or_else(
                || base(pattern),
                |folder| {
                    let (dir, rest) = base(&format!("{}/", folder.trim_end_matches('/')));
                    let rest = rest.trim_matches('/');
                    (dir.join(rest), pattern.to_owned())
                },
            );
            let mut files = config_matches(&dir, &[pattern]);
            files.retain(|path| {
                let name = format!("./{}", rel_path(&dir, path));
                is_script(path) && filter.as_ref().is_none_or(|filter| filter.is_match(&name))
            });
            files
        };
        let (excluded, wanted): (Vec<&String>, Vec<&String>) =
            glob.patterns.iter().partition(|p| p.starts_with('!'));
        let excluded: HashSet<PathBuf> = excluded
            .into_iter()
            .flat_map(|pattern| matched(pattern.trim_start_matches('!')))
            .collect();
        wanted
            .into_iter()
            .flat_map(|pattern| matched(pattern))
            .filter(|path| !excluded.contains(path) && path != from)
            .collect()
    }

    fn run_files(&self, path: &Path, module: &Module) -> Vec<PathBuf> {
        let owner = self.owner(path).and_then(|ws| self.workspace_paths.get(ws));
        let commands = module.commands.iter();
        commands
            .flat_map(|command| scripts::parse(command).files)
            .flat_map(|file| owner.map_or_else(Vec::new, |dir| source_candidates(dir, &file)))
            .filter(|file| is_script(file) && file.starts_with(&self.root))
            .collect()
    }

    fn twin_imports(
        &self,
        module: &Module,
        imports: &[(Target, Option<PathBuf>)],
        reexports: &[(Target, Option<PathBuf>)],
    ) -> Vec<(Import, PathBuf)> {
        let mut out = Vec::new();
        for (import, (_, file)) in module.imports.iter().zip(imports) {
            let beside = file
                .as_ref()
                .and_then(|file| script_beside(file, &import.specifier));
            let scripts = file.iter().flat_map(|file| self.twins(file));
            let scripts = scripts.chain(beside);
            out.extend(scripts.map(|script| (import.clone(), script)));
        }
        for (reexport, (_, file)) in module.reexports.iter().zip(reexports) {
            let names = match &reexport.kind {
                ReExportKind::Named { imported, .. } => vec![parse::Binding {
                    name: imported.clone(),
                    members: None,
                }],
                _ => Vec::new(),
            };
            let import = quiet_import(names);
            let scripts = file.iter().flat_map(|file| self.twins(file));
            out.extend(scripts.map(|script| (import.clone(), script)));
        }
        out
    }

    fn build(&mut self, entries: &BTreeSet<PathBuf>) {
        let mut frontier: Vec<PathBuf> = entries
            .iter()
            .filter(|p| p.is_file() && !self.index.contains_key(*p))
            .cloned()
            .collect();
        for path in &frontier {
            let index = self.nodes.len();
            _ = self.index.insert(path.clone(), index);
            self.nodes.push(Node {
                path: path.clone(),
                rel: rel_path(&self.root, path),
                ws: self.owner(path),
                module: Module::default(),
                import_targets: Vec::new(),
                reexport_targets: Vec::new(),
            });
        }
        while !frontier.is_empty() {
            let parsed: Vec<Parsed> = frontier
                .par_iter()
                .map(|path| {
                    let _reading = rasp_crash::reading(crate::deadcode::ENGINE, path);
                    let mut module =
                        read_module(path, self.string_files.contains(path), self.tells);
                    let mut imports: Vec<(Target, Option<PathBuf>)> = module
                        .imports
                        .iter()
                        .map(|i| self.target(path, &i.specifier))
                        .collect();
                    let found: Vec<PathBuf> = module
                        .globs
                        .iter()
                        .flat_map(|g| self.globbed(path, g))
                        .collect();
                    for file in found {
                        module.imports.push(Import {
                            specifier: String::new(),
                            pos: 0,
                            names: Vec::new(),
                            all: true,
                            type_only: false,
                            namespace: None,
                        });
                        imports.push((Target::Skip, Some(file)));
                    }
                    let urls = std::mem::take(&mut module.urls).into_iter();
                    let urls = urls.map(|(pos, url)| {
                        let is_path = url.starts_with(['.', '/']);
                        (pos, if is_path { url } else { format!("./{url}") })
                    });
                    let named: Vec<_> = urls.chain(std::mem::take(&mut module.named)).collect();
                    for (pos, specifier) in named {
                        let (target, Some(file)) = self.target(path, &specifier) else {
                            continue;
                        };
                        module.imports.push(Import {
                            specifier,
                            pos,
                            names: Vec::new(),
                            all: true,
                            type_only: false,
                            namespace: None,
                        });
                        imports.push((target, Some(file)));
                    }
                    for file in self.run_files(path, &module) {
                        module.imports.push(quiet_import(Vec::new()));
                        imports.push((Target::Skip, Some(file)));
                    }
                    let reexports: Vec<(Target, Option<PathBuf>)> = module
                        .reexports
                        .iter()
                        .map(|r| self.target(path, &r.specifier))
                        .collect();
                    for (import, (_, file)) in module.imports.iter_mut().zip(&imports) {
                        import.all |= file.is_some() && *file == self.unmapped(&import.specifier);
                    }
                    for (import, script) in self.twin_imports(&module, &imports, &reexports) {
                        module.imports.push(import);
                        imports.push((Target::Skip, Some(script)));
                    }
                    (path.clone(), module, imports, reexports)
                })
                .collect();
            let mut next = Vec::new();
            for (path, module, imports, reexports) in parsed {
                let mut link = |(target, file): (Target, Option<PathBuf>)| -> Target {
                    let Some(file) = file else {
                        return target;
                    };
                    if let Some(index) = self.index.get(&file) {
                        return Target::File(*index);
                    }
                    let index = self.nodes.len();
                    _ = self.index.insert(file.clone(), index);
                    self.nodes.push(Node {
                        rel: rel_path(&self.root, &file),
                        ws: self.owner(&file),
                        path: file.clone(),
                        module: Module::default(),
                        import_targets: Vec::new(),
                        reexport_targets: Vec::new(),
                    });
                    next.push(file);
                    Target::File(index)
                };
                let import_targets: Vec<Target> = imports.into_iter().map(&mut link).collect();
                let reexport_targets: Vec<Target> = reexports.into_iter().map(&mut link).collect();
                if let Some(node) = self.index.get(&path).and_then(|i| self.nodes.get_mut(*i)) {
                    node.module = module;
                    node.import_targets = import_targets;
                    node.reexport_targets = reexport_targets;
                }
            }
            frontier = next;
        }
    }
}

struct Marker<'g> {
    nodes: &'g [Node],
    used: Vec<Used>,
    seen: HashSet<(usize, String)>,
    seen_all: HashSet<usize>,
}

impl Marker<'_> {
    fn mark(
        &mut self,
        file: usize,
        name: &str,
        members: Option<&BTreeSet<String>>,
        namespace: Option<&str>,
    ) {
        if !self.seen.insert((file, format!("{name}\0{members:?}"))) {
            return;
        }
        let Some(node) = self.nodes.get(file) else {
            return;
        };
        if let Some(used) = self.used.get_mut(file) {
            if let Some(ns) = namespace {
                _ = used.namespaces.insert(ns.to_owned());
            }
            let slot = used
                .names
                .entry(name.to_owned())
                .or_insert_with(|| Some(BTreeSet::new()));
            match (slot.as_mut(), members) {
                (Some(set), Some(m)) => set.extend(m.iter().cloned()),
                _ => *slot = None,
            }
        }
        let local = node.module.exports.iter().any(|e| e.name == name);
        let mut forwarded = false;
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            let Target::File(to) = target else {
                continue;
            };
            match &reexport.kind {
                ReExportKind::Named { imported, exported } if exported == name => {
                    forwarded = true;
                    let imported = imported.clone();
                    self.mark(*to, &imported, members, None);
                }
                ReExportKind::Namespace { exported } if exported == name => {
                    forwarded = true;
                    match members {
                        Some(m) => {
                            for member in m.clone() {
                                self.mark(*to, &member, None, Some(name));
                            }
                        }
                        None => self.mark_all(*to, true),
                    }
                }
                _ => {}
            }
        }
        if !local && !forwarded && name != "default" {
            let stars: Vec<usize> = node
                .module
                .reexports
                .iter()
                .zip(&node.reexport_targets)
                .filter_map(|(r, t)| match (&r.kind, t) {
                    (ReExportKind::Star, Target::File(to)) => Some(*to),
                    _ => None,
                })
                .collect();
            for to in stars {
                self.mark(to, name, members, namespace);
            }
        }
    }

    fn mark_all(&mut self, file: usize, namespace: bool) {
        if !self.seen_all.insert(file * 2 + usize::from(namespace)) {
            return;
        }
        if let Some(used) = self.used.get_mut(file) {
            if namespace {
                used.namespace_all = true;
            } else {
                used.all = true;
            }
        }
        let Some(node) = self.nodes.get(file) else {
            return;
        };
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            let Target::File(to) = target else {
                continue;
            };
            match &reexport.kind {
                ReExportKind::Named { imported, .. } => {
                    let imported = imported.clone();
                    self.mark(*to, &imported, None, None);
                }
                ReExportKind::Star | ReExportKind::Namespace { .. } => {
                    self.mark_all(*to, namespace);
                }
            }
        }
    }
}

fn workspace_patterns(root: &Path, config: &KnipConfig) -> Vec<String> {
    let pnpm = root.join("pnpm-workspace.yaml");
    let listed = crate::skipped::text(&pnpm)
        .and_then(|text| {
            crate::skipped::parsed(&pnpm, &text, serde_yaml_ng::from_str::<Json>(&text))
        })
        .and_then(|doc| doc.get("packages").cloned())
        .or_else(|| {
            let text = crate::skipped::text(&root.join("package.json"))?;
            let manifest: Json = serde_json::from_str(&text).ok()?;
            let workspaces = manifest.get("workspaces")?;
            workspaces.get("packages").or(Some(workspaces)).cloned()
        });
    listed
        .as_ref()
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .chain(config.workspaces.iter().map(|(key, _)| key.as_str()))
        .map(|pattern| {
            let (sign, body) = pattern
                .strip_prefix('!')
                .map_or(("", pattern), |rest| ("!", rest));
            let body = body
                .strip_prefix("./")
                .unwrap_or(body)
                .trim_end_matches('/');
            format!("{sign}{body}/package.json")
        })
        .filter(|pattern| pattern != "./package.json")
        .collect()
}

fn is_ignored(config: &KnipConfig, workspace: &str) -> bool {
    config
        .ignore_workspaces
        .iter()
        .any(|p| super::glob::compile(p).is_some_and(|r| r.is_match(workspace)))
}

fn ignored_workspaces(root: &Path, config: &KnipConfig) -> Vec<PathBuf> {
    if config.ignore_workspaces.is_empty() {
        return Vec::new();
    }
    config_matches(root, &workspace_patterns(root, config))
        .iter()
        .filter_map(|manifest| manifest.parent())
        .filter(|dir| *dir != root && is_ignored(config, &rel_path(root, dir)))
        .map(Path::to_path_buf)
        .collect()
}

fn member_manifests(root: &Path, config: &KnipConfig) -> Vec<PathBuf> {
    let patterns = workspace_patterns(root, config);
    let is_shallow = patterns.iter().all(|pattern| !pattern.contains("**"));
    find_configs(root, &[&patterns], !is_shallow)
        .pop()
        .unwrap_or_default()
}

fn discover_workspaces(root: &Path, config: &KnipConfig) -> Vec<Ws> {
    let mut dirs: Vec<(String, PathBuf)> = vec![(".".to_owned(), root.to_path_buf())];
    for manifest in member_manifests(root, config) {
        if let Some(dir) = manifest.parent()
            && dir != root
            && crate::skipped::text(&manifest).is_some_and(|text| {
                let value = serde_json::from_str::<Json>(&text);
                crate::skipped::parsed(&manifest, &text, value).is_some()
            })
        {
            dirs.push((rel_path(root, dir), dir.to_path_buf()));
        }
    }
    dirs.retain(|(rel, dir)| {
        rasp_write::is_there(&dir.join("package.json")) && !is_ignored(config, rel)
    });
    dirs.sort();
    dirs.dedup();
    let mut list: Vec<Ws> = dirs
        .into_iter()
        .map(|(rel, dir)| {
            let path = dir.join("package.json");
            let manifest_text = crate::skipped::text(&path).unwrap_or_default();
            let manifest = serde_json::from_str(&manifest_text);
            let manifest =
                crate::skipped::parsed(&path, &manifest_text, manifest).unwrap_or(Json::Null);
            let deps = names(manifest.get("dependencies"));
            let dev = names(manifest.get("devDependencies"));
            let peer: BTreeSet<String> = names(manifest.get("peerDependencies"))
                .into_iter()
                .collect();
            let optional = names(manifest.get("optionalDependencies"));
            let optional_peer: BTreeSet<String> = peer
                .iter()
                .filter(|p| {
                    manifest
                        .pointer(&format!(
                            "/peerDependenciesMeta/{}/optional",
                            p.replace('~', "~0").replace('/', "~1")
                        ))
                        .and_then(Json::as_bool)
                        == Some(true)
                })
                .cloned()
                .collect();
            let all: BTreeSet<String> = deps
                .iter()
                .chain(&dev)
                .chain(&peer)
                .chain(&optional)
                .cloned()
                .collect();
            Ws {
                name: manifest
                    .get("name")
                    .and_then(Json::as_str)
                    .unwrap_or(&rel)
                    .to_owned(),
                engines: names(manifest.get("engines")).into_iter().collect(),
                private: manifest
                    .get("private")
                    .and_then(Json::as_bool)
                    .unwrap_or(false),
                scope: config.workspace(&rel),
                rel,
                dir,
                manifest,
                manifest_text,
                deps: deps.into_iter().chain(optional.iter().cloned()).collect(),
                optional: optional.into_iter().collect(),
                dev,
                peer,
                optional_peer,
                all,
                ..Ws::default()
            }
        })
        .collect();
    let dirs = Dirs::of(&list);
    for ws in &mut list {
        ws.ancestors = dirs.above(&ws.dir).skip(1).collect();
    }
    list
}

#[derive(Debug, Default)]
struct Dirs(HashMap<PathBuf, usize>);

impl Dirs {
    fn of(workspaces: &[Ws]) -> Self {
        let mut dirs = HashMap::with_capacity(workspaces.len());
        for (index, ws) in workspaces.iter().enumerate() {
            _ = dirs.entry(ws.dir.clone()).or_insert(index);
        }
        Self(dirs)
    }

    fn above(&self, path: &Path) -> impl Iterator<Item = usize> {
        path.ancestors().filter_map(|dir| self.0.get(dir).copied())
    }

    fn owner(&self, path: &Path) -> Option<usize> {
        self.above(path).next()
    }
}

fn install_metadata(ws: &mut Ws, root: &Path, production: bool, lock: &binaries::Lock) {
    let packages: Vec<String> = ws
        .deps
        .iter()
        .chain(&ws.peer)
        .chain(if production { [].iter() } else { ws.dev.iter() })
        .cloned()
        .collect();
    for package in packages {
        let Some(manifest) = find_manifest(&ws.dir, root, &package) else {
            if !lock.contains_key(&package) {
                _ = ws.unjudged.insert(package.clone());
            }
            let known = binaries::describe(lock, &package, &ws.all);
            for name in known.binaries {
                _ = ws.binaries.entry(name).or_default().insert(package.clone());
            }
            for peer in known.peers {
                _ = ws.hosts.entry(peer).or_default().insert(package.clone());
            }
            if known.unnamed {
                _ = ws.unnamed.insert(package);
            }
            continue;
        };
        for name in binaries::binary_names(&package, manifest.get("bin")) {
            _ = ws.binaries.entry(name).or_default().insert(package.clone());
        }
        for peer in names(manifest.get("peerDependencies")) {
            _ = ws.hosts.entry(peer).or_default().insert(package.clone());
        }
        if !package.starts_with("@types/")
            && (manifest.get("types").is_some() || manifest.get("typings").is_some())
        {
            _ = ws.has_types.insert(package);
        }
    }
}

fn expand(patterns: &[String], production: bool) -> Vec<String> {
    patterns
        .iter()
        .filter_map(|p| match p.strip_suffix('!') {
            Some(stripped) => Some(stripped.to_owned()),
            None if production => None,
            None => Some(p.clone()),
        })
        .collect()
}

pub(crate) fn is_own_project(manifest: &Path) -> bool {
    crate::skipped::text(manifest)
        .and_then(|text| serde_json::from_str::<Json>(&text).ok())
        .is_some_and(|manifest| {
            [
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "scripts",
            ]
            .iter()
            .any(|key| manifest.get(key).is_some())
        })
}

struct Files {
    own: Vec<PathBuf>,
    apart: BTreeSet<PathBuf>,
    separate: HashSet<PathBuf>,
    tsconfigs: Vec<PathBuf>,
    manifests: Vec<PathBuf>,
}

fn project_files(root: &Path, owned: &HashSet<PathBuf>) -> Files {
    let mut walk = rasp_grep::ignore::WalkBuilder::new(root);
    _ = walk
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(true)
        .require_git(false)
        .parents(true)
        .filter_entry(|e| {
            let name = e.file_name();
            name != "node_modules" && name != ".git"
        });
    let found = crate::survey::files_below(&walk, |entry| {
        is_script(entry.path())
            || super::elsewhere::lang_of(entry.path()).is_some()
            || entry.file_name().to_str().is_some_and(is_tsconfig)
    });
    let (mut files, others): (Vec<PathBuf>, Vec<PathBuf>) =
        found.into_iter().partition(|path| is_script(path));
    let (manifests, mut tsconfigs): (Vec<PathBuf>, Vec<PathBuf>) = others
        .into_iter()
        .partition(|path| super::elsewhere::lang_of(path).is_some());
    let separate: HashSet<PathBuf> = manifests
        .iter()
        .filter(|path| path.ends_with("package.json") && is_own_project(path))
        .filter_map(|manifest| manifest.parent())
        .filter(|dir| !owned.contains(*dir))
        .map(Path::to_path_buf)
        .collect();
    for list in [&mut files, &mut tsconfigs] {
        list.sort();
    }
    let (apart, files): (Vec<PathBuf>, Vec<PathBuf>) = files
        .into_iter()
        .partition(|file| is_separate(file, &separate, owned));
    tsconfigs.retain(|file| !is_separate(file, &separate, owned));
    Files {
        own: files,
        apart: apart.into_iter().collect(),
        separate,
        tsconfigs,
        manifests,
    }
}

fn is_separate(file: &Path, separate: &HashSet<PathBuf>, owned: &HashSet<PathBuf>) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| !owned.contains(*dir))
        .any(|dir| separate.contains(dir))
}

fn reaching_out(
    files: BTreeSet<PathBuf>,
    separate: &HashSet<PathBuf>,
    names: &[String],
) -> BTreeSet<PathBuf> {
    let files: Vec<PathBuf> = files.into_iter().collect();
    let names = aho_corasick::AhoCorasick::new(names).ok();
    files
        .into_par_iter()
        .filter(|file| {
            let dirs = file.ancestors().skip(1);
            let depth = dirs.take_while(|dir| !separate.contains(*dir)).count();
            let above = "../".repeat(depth + 1);
            crate::skipped::text(file).is_some_and(|text| {
                text.contains(&above) || names.as_ref().is_none_or(|names| names.is_match(&text))
            })
        })
        .collect()
}

const RESOLVER_WORDS: usize = 40;

fn implied_dependencies(plugin: &str, text: &str) -> Vec<String> {
    match plugin {
        "postcss" if text.contains("tailwindcss") => vec!["postcss".to_owned()],
        "eslint" => ["import/resolver", "import-x/resolver"]
            .iter()
            .filter_map(|key| text.split_once(key))
            .flat_map(|(_, rest)| tokens(rest).into_iter().take(RESOLVER_WORDS))
            .map(|word| format!("eslint-import-resolver-{word}"))
            .collect(),
        "vitest" | "vite" if text.contains("coverage") => {
            let provider = if text.contains("istanbul") {
                "istanbul"
            } else {
                "v8"
            };
            vec![format!("@vitest/coverage-{provider}")]
        }
        "semantic-release" => expression(r#"["']?\bpreset["']?\s*:\s*["']?([\w-]+)"#)
            .map_or_default(|preset| {
                preset
                    .captures_iter(text)
                    .filter_map(|found| found.get(1))
                    .map(|name| format!("conventional-changelog-{}", name.as_str()))
                    .collect()
            }),
        _ => Vec::new(),
    }
}

fn site_roots(manifest: &Json) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let scripts = manifest.get("scripts").and_then(Json::as_object);
    for script in scripts
        .into_iter()
        .flat_map(|scripts| scripts.values())
        .filter_map(Json::as_str)
    {
        for command in script.split("vitepress ").skip(1) {
            let command = command.split(['&', '|', ';']).next().unwrap_or("");
            out.extend(
                command
                    .split_whitespace()
                    .filter(|word| !matches!(*word, "dev" | "build" | "preview" | "serve"))
                    .map(|word| {
                        word.trim_matches(['"', '\''])
                            .trim_start_matches("./")
                            .trim_end_matches('/')
                    })
                    .filter(|root| !root.is_empty() && !root.starts_with(['-', '.', '/']))
                    .map(str::to_owned),
            );
        }
    }
    out
}

fn page_references(dir: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    let mut packages = Vec::new();
    let Some(import) = expression(
        r#"(?m)^\s*(?:import\b[^"'\n]*|\}\s*from\s*)["']([^"']+)["']|^<<<\s*(\S+?\.\w+)|\bimport\s*\(\s*(?:/\*[^*]*\*/\s*)*["']((?:\.|@/)[^"']+)["']"#,
    ) else {
        return (files, packages);
    };
    let mut walk = rasp_grep::ignore::WalkBuilder::new(dir);
    _ = walk.filter_entry(|e| e.file_name() != "node_modules");
    for entry in crate::skipped::walked(&walk) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let Some(text) = crate::skipped::text(path) else {
            continue;
        };
        for found in import.captures_iter(&text) {
            let Some(value) = found.iter().skip(1).flatten().next().map(|m| m.as_str()) else {
                continue;
            };
            let from = path.parent().unwrap_or(dir);
            if let Some(rest) = value.strip_prefix("@/") {
                files.extend(
                    from.ancestors()
                        .take_while(|p| p.starts_with(dir))
                        .map(|p| p.join(rest)),
                );
            } else if value.starts_with('.') {
                files.push(PathBuf::from(absolute(from, value)));
            } else {
                packages.push(value.to_owned());
            }
        }
    }
    (files, packages)
}

fn css_dependencies(dir: &Path) -> Vec<String> {
    let Some(regex) = expression(
        r#"@(?:import|plugin|config|reference)\s+(?:url\()?["']?~?([^"'()\s.~/:;{}][^"'()\s:;{}]*)["')]"#,
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut walk = rasp_grep::ignore::WalkBuilder::new(dir);
    _ = walk.filter_entry(|e| e.file_name() != "node_modules");
    for entry in crate::skipped::walked(&walk) {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e == "css" || e == "scss" || e == "pcss")
            && let Some(text) = crate::skipped::text_in_any_encoding(path)
        {
            out.extend(
                regex
                    .captures_iter(&text)
                    .filter_map(|c| c.get(1))
                    .filter_map(|m| package_name(m.as_str())),
            );
        }
    }
    out
}

const LINTERS: &[&str] = &[
    "biome",
    "eslint",
    "oxlint",
    "prettier",
    "remark",
    "stylelint",
];

fn loaded_by_the_linter(dir: &Path) -> Vec<String> {
    let mut loaded = Vec::new();
    for path in crate::config::FILE_NAMES.iter().map(|name| dir.join(name)) {
        let text = crate::skipped::text_in_any_encoding(&path).unwrap_or_default();
        let config: Json = toml::from_str(&text).unwrap_or_default();
        let Some(own) = config.pointer("/lint/javascript") else {
            continue;
        };
        let overrides = own.get("overrides").and_then(Json::as_array);
        for place in overrides.into_iter().flatten().chain([own]) {
            for key in ["extends", "js_plugins"] {
                if let Some(value) = place.get(key) {
                    collect_strings(value, &mut loaded);
                }
            }
        }
        if own.get("type_aware") == Some(&Json::Bool(true)) {
            loaded.push("oxlint-tsgolint".to_owned());
        }
    }
    loaded
}

fn config_inputs(root: &Path, ws: &Ws, plugin: &str, path: &Path) -> (Vec<PathBuf>, Vec<Patterns>) {
    let source = crate::skipped::text(path).unwrap_or_default();
    source_inputs(root, ws, plugin, path, &source)
}

fn mocha_settings(path: &Path, text: &str) -> Option<Json> {
    if is_script(path) {
        return parse::config_object(path, text);
    }
    let text = text.trim_start_matches('\u{feff}');
    let script = format!("module.exports = {text}");
    parse::config_object(Path::new("mocharc.js"), &script)
        .filter(Json::is_object)
        .or_else(|| crate::skipped::parsed(path, text, serde_yaml_ng::from_str(text)))
}

fn mocha_tests(root: &Path, dir: &Path, settings: &Json) -> Patterns {
    let deep = settings.get("recursive").and_then(Json::as_bool) == Some(true);
    let mut specs = Vec::new();
    match settings.get("spec") {
        Some(spec) => value_strings(spec, &mut specs),
        None if deep => specs.push("test".to_owned()),
        None => {}
    }
    specs.retain(|spec| !spec.starts_with('!'));
    let mut left_out = Vec::new();
    for name in ["ignore", "exclude"] {
        if let Some(value) = settings.get(name) {
            value_strings(value, &mut left_out);
        }
    }
    let plain = |spec: &String| !spec.starts_with("./");
    left_out.retain(|spec| plain(spec) && specs.iter().all(plain));
    let inside = |spec: &str| {
        let path = PathBuf::from(absolute(dir, spec));
        let all = if deep { "**/*" } else { "*" };
        let folder = path.is_dir();
        rel_path(root, &if folder { path.join(all) } else { path })
    };
    let mut tests = Patterns::default();
    for spec in &specs {
        tests.add(&inside(spec));
    }
    for spec in &left_out {
        let path = absolute(dir, spec);
        tests.add(&format!("!{}", rel_path(root, Path::new(&path))));
    }
    tests
}

fn manifest_inputs(root: &Path, ws: &Ws) -> (Vec<PathBuf>, Vec<Patterns>) {
    let mut files = Vec::new();
    let mut patterns = Vec::new();
    for (key, settings) in [
        ("ava", &["files", "require"][..]),
        ("jest", &[]),
        ("mocha", &["file", "require", "spec"]),
    ] {
        let Some(object) = ws.manifest.get(key).and_then(Json::as_object) else {
            continue;
        };
        let value = Json::Object(
            object
                .iter()
                .filter(|(name, _)| settings.is_empty() || settings.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
        );
        let source = format!("module.exports = {value}");
        let path = ws.dir.join("package.js");
        let (named, matched) = source_inputs(root, ws, key, &path, &source);
        files.extend(named);
        patterns.extend(matched);
        if key == "mocha" {
            let settings = Json::Object(object.clone());
            patterns.push(mocha_tests(root, &ws.dir, &settings));
        }
    }
    (files, patterns)
}

fn source_inputs(
    root: &Path,
    ws: &Ws,
    plugin: &str,
    path: &Path,
    source: &str,
) -> (Vec<PathBuf>, Vec<Patterns>) {
    let module = parse::parse(path, source, true);
    module_inputs(root, ws, plugin, path, source, &module)
}

fn module_inputs(
    root: &Path,
    ws: &Ws,
    plugin: &str,
    path: &Path,
    source: &str,
    module: &Module,
) -> (Vec<PathBuf>, Vec<Patterns>) {
    let runs_tasks = matches!(plugin, "grunt" | "gulp" | "laravel-mix");
    let dir = path.parent().unwrap_or(&ws.dir);
    let is_gulpfile = |name: &std::ffi::OsStr| name.to_string_lossy().starts_with("gulpfile.");
    let dir = dir
        .parent()
        .filter(|_| plugin == "gulp" && dir.file_name().is_some_and(is_gulpfile))
        .unwrap_or(dir);
    let existing = |folder: &str| {
        let folder = PathBuf::from(absolute(dir, folder));
        folder.is_dir().then_some(folder)
    };
    let config = parse::config_object(path, source).unwrap_or_default();
    let configs = config
        .as_array()
        .map_or_else(|| std::slice::from_ref(&config), Vec::as_slice);
    let mut folders: Vec<PathBuf> = configs
        .iter()
        .flat_map(|config| [config.get("context"), config.get("rootDir")])
        .filter_map(|folder| existing(folder?.as_str()?))
        .collect();
    if folders.is_empty() {
        folders.extend(module.folders.iter().filter_map(|folder| existing(folder)));
        folders.push(dir.to_path_buf());
        if matches!(plugin, "" | "jest" | "vitest") && dir != ws.dir {
            folders.push(ws.dir.clone());
        }
    }
    let shared = ws
        .plugins
        .iter()
        .find(|found| found.name == plugin && SHARED.contains(&plugin))
        .map(|found| &found.files);
    let bases: Vec<&Path> = folders
        .iter()
        .map(PathBuf::as_path)
        .chain([dir, ws.dir.as_path()])
        .chain(
            shared
                .into_iter()
                .flatten()
                .filter_map(|path| path.parent()),
        )
        .collect();
    let clean = |text: &str| {
        text.trim_start_matches("<rootDir>/")
            .trim_start_matches("./")
            .to_owned()
    };
    let mut files = Vec::new();
    for input in &module.inputs {
        let value = &input.text;
        if (input.in_files && LINTERS.contains(&plugin))
            || (input.is_outside && builds::is_bundler(plugin))
            || (input.no_source && runs_tasks)
            || value.contains(['*', '\n'])
            || value.is_empty()
            || Path::new(value).is_absolute()
            || module.imports.iter().any(|i| i.specifier == *value)
        {
            continue;
        }
        let relative =
            value.starts_with('.') || value.starts_with("<rootDir>/") || input.role == Role::Setup;
        let value = clean(value);
        for base in &bases {
            let target = base.join(&value);
            if target.is_file() && is_script(&target) {
                files.extend(dunce::canonicalize(&target));
                break;
            }
            if relative && !target.is_dir() {
                let found = ["ts", "tsx", "mts", "js", "jsx", "mjs", "cjs"]
                    .iter()
                    .map(|ext| base.join(format!("{value}.{ext}")))
                    .find(|p| p.is_file());
                if let Some(found) = found {
                    files.extend(dunce::canonicalize(found));
                    break;
                }
            }
        }
    }
    if plugin == "karma" && config.get("files").is_some_and(Json::is_array) {
        return (files, vec![karma_files(root, dir, &config)]);
    }
    let loaded = module
        .inputs
        .iter()
        .filter(|input| matches!(plugin, "ava" | "karma") && input.in_files)
        .map(|input| &input.text)
        .filter(|text| text.starts_with('!') || text.contains('*'));
    let placed = |names: Vec<&String>| {
        let mut patterns = Patterns::default();
        for pattern in names {
            let (sign, body) = pattern
                .strip_prefix('!')
                .map_or(("", pattern.as_str()), |rest| ("!", rest));
            for folder in &folders {
                let path = absolute(folder, &clean(body));
                let path = rel_path(root, Path::new(&path));
                patterns.add(&format!("{sign}{path}"));
                if sign == "!" && !body.contains('*') {
                    patterns.add(&format!("!{path}/**"));
                }
            }
        }
        patterns
    };
    let mut patterns = vec![placed(module.patterns.iter().chain(loaded).collect())];
    patterns.push(placed(page_patterns(source, module).iter().collect()));
    if runs_tasks {
        let named = |source: &&String| {
            source.starts_with('!')
                || clean(source)
                    .split('/')
                    .next()
                    .is_some_and(|first| !first.contains(['*', '{', '?']))
        };
        patterns.extend(
            module
                .sources
                .iter()
                .map(|sources| placed(sources.iter().filter(named).collect())),
        );
    }
    (files, patterns)
}

const PAGE_PLUGINS: &[&str] = &[
    "unplugin-vue-components",
    "unplugin-vue-router",
    "vite-plugin-pages",
    "vue-router/vite",
];

fn page_patterns(source: &str, module: &Module) -> Vec<String> {
    if !PAGE_PLUGINS.iter().any(|name| source.contains(name)) {
        return Vec::new();
    }
    let folders = module
        .inputs
        .iter()
        .filter(|input| input.role == Role::Pages);
    folders
        .map(|input| input.text.trim_end_matches('/'))
        .map(|folder| format!("{folder}/**/*.{PAGE_EXTENSIONS}"))
        .collect()
}

const PAGE_EXTENSIONS: &str = "{js,jsx,md,ts,tsx,vue}";

fn karma_files(root: &Path, dir: &Path, config: &Json) -> Patterns {
    let base = config.get("basePath").and_then(Json::as_str);
    let folder = PathBuf::from(absolute(dir, base.unwrap_or_default()));
    let mut patterns = Patterns::default();
    for (key, sign) in [("files", ""), ("exclude", "!")] {
        let items = config.get(key).and_then(Json::as_array);
        for item in items.into_iter().flatten() {
            if let Some(pattern) = item.as_str().or_else(|| item.get("pattern")?.as_str()) {
                let path = absolute(&folder, pattern);
                patterns.add(&format!("{sign}{}", rel_path(root, Path::new(&path))));
            }
        }
    }
    patterns
}

fn setting_words(value: &Json, out: &mut Vec<String>) {
    match value {
        Json::String(text) => out.extend(tokens(text)),
        Json::Array(items) => items.iter().for_each(|item| setting_words(item, out)),
        Json::Object(map) => map
            .iter()
            .filter(|(key, _)| !parse::leaves_out(key))
            .for_each(|(_, item)| setting_words(item, out)),
        _ => {}
    }
}

fn config_words(path: &Path, text: &str) -> Vec<String> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.starts_with("tsconfig") || name.starts_with("jsconfig") {
        return Vec::new();
    }
    if path
        .parent()
        .is_some_and(|dir| dir.ends_with(".github/workflows"))
    {
        let mut runs = Vec::new();
        yaml_runs(
            &serde_yaml_ng::from_str(text).unwrap_or_default(),
            None,
            &mut runs,
        );
        return runs.iter().flat_map(|(_, run)| tokens(run)).collect();
    }
    let value = crate::deep_json::from_str::<Json>(text)
        .ok()
        .or_else(|| serde_yaml_ng::from_str(text).ok())
        .filter(|value| value.is_object() || value.is_array());
    let Some(value) = value else {
        return tokens(text);
    };
    let mut words = Vec::new();
    setting_words(&value, &mut words);
    words
}

fn json_scripts(ws: &Path, path: &Path, text: &str) -> Vec<PathBuf> {
    config_words(path, text)
        .iter()
        .filter(|token| is_script(Path::new(token)))
        .filter_map(|token| {
            [path.parent().unwrap_or(ws), ws]
                .iter()
                .map(|dir| dir.join(token))
                .find(|file| rasp_write::is_there(file))
        })
        .filter_map(|file| dunce::canonicalize(file).ok())
        .collect()
}

fn script_configs(dir: &Path, manifest: &Json) -> Vec<(String, PathBuf)> {
    let scripts = manifest.get("scripts").and_then(Json::as_object);
    scripts
        .into_iter()
        .flatten()
        .filter_map(|(_, script)| script.as_str())
        .flat_map(|script| scripts::parse(script).configs)
        .map(|(binary, config)| (binary, PathBuf::from(absolute(dir, &config))))
        .filter(|(_, path)| rasp_write::is_there(path))
        .collect()
}

fn config_matches(dir: &Path, patterns: &[String]) -> Vec<PathBuf> {
    find_configs(dir, &[patterns], true)
        .pop()
        .unwrap_or_default()
}

fn find_configs(dir: &Path, lists: &[&[String]], obeys_ignores: bool) -> Vec<Vec<PathBuf>> {
    let mut out = vec![Vec::new(); lists.len()];
    let mut sets = Vec::new();
    let mut folders: Vec<(String, Option<usize>)> = Vec::new();
    for (index, (list, found)) in lists.iter().zip(&mut out).enumerate() {
        let mut set = Vec::new();
        for pattern in *list {
            if pattern == "package.json" {
                continue;
            }
            let body = pattern.strip_prefix("./").unwrap_or(pattern);
            let base = base_dir(pattern);
            if base == body && !pattern.starts_with('!') {
                let path = dir.join(base);
                if path.is_file() {
                    found.push(path);
                }
                continue;
            }
            let depth = (!body.contains("**")).then(|| body.matches('/').count());
            folders.push((base.to_owned(), depth));
            set.push(pattern.clone());
        }
        if !set.is_empty() {
            sets.push((index, Patterns::new(&set)));
        }
    }
    if sets.is_empty() {
        return out;
    }
    let top = dir.to_path_buf();
    let enters = move |entry: &rasp_grep::ignore::DirEntry| {
        if entry.file_name() == "node_modules" || entry.file_name() == ".git" {
            return false;
        }
        if entry.file_type().is_some_and(|kind| !kind.is_dir()) || entry.depth() == 0 {
            return true;
        }
        let rel = rel_path(&top, entry.path());
        folders.iter().any(|(base, depth)| {
            let above = |outer: &str, inner: &str| {
                inner.strip_prefix(outer).is_some_and(|rest| {
                    outer.is_empty() || rest.is_empty() || rest.starts_with('/')
                })
            };
            above(&rel, base)
                || (above(base, &rel) && depth.is_none_or(|depth| entry.depth() <= depth))
        })
    };
    let mut walk = rasp_grep::ignore::WalkBuilder::new(dir);
    _ = walk
        .hidden(false)
        .git_ignore(obeys_ignores)
        .git_exclude(obeys_ignores)
        .git_global(obeys_ignores)
        .filter_entry(enters);
    for entry in crate::skipped::walked(&walk) {
        if entry.file_type().is_none_or(|kind| kind.is_dir()) {
            continue;
        }
        let rel = rel_path(dir, entry.path());
        for (index, set) in &sets {
            if set.matches(&rel)
                && let Some(found) = out.get_mut(*index)
            {
                found.push(entry.path().to_path_buf());
            }
        }
    }
    out
}

const HTML_PLUGINS: &[&str] = &["bun", "electron-vite", "parcel", "vite", "webpack", "wxt"];

#[derive(Default)]
struct Pages {
    scripts: Vec<PathBuf>,
    globs: Vec<Patterns>,
    code: Vec<String>,
}

fn vite_roots(ws: &Ws) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in ws.plugins.iter().flat_map(|plugin| &plugin.files) {
        if is_script(path)
            && let Some(text) = crate::skipped::text(path)
            && let Some(config) = parse::config_object(path, &text)
            && let Some(root) = config.get("root").and_then(Json::as_str)
        {
            for base in [path.parent().unwrap_or(&ws.dir), &ws.dir] {
                let root = PathBuf::from(absolute(base, root));
                if root.is_dir()
                    && root != ws.dir
                    && root.starts_with(&ws.dir)
                    && !out.contains(&root)
                {
                    out.push(root);
                }
            }
        }
    }
    out
}

fn html_entries(root_dir: &Path, ws: &Ws) -> Pages {
    if !ws
        .plugins
        .iter()
        .any(|plugin| HTML_PLUGINS.contains(&plugin.name.as_str()))
    {
        return Pages::default();
    }
    let mut roots = vec![ws.dir.clone()];
    roots.extend(vite_roots(ws));
    let mut pages = vec!["index.html".to_owned()];
    let scripts = ws.manifest.get("scripts").and_then(Json::as_object);
    for script in scripts
        .into_iter()
        .flatten()
        .filter_map(|(_, s)| s.as_str())
    {
        pages.extend(tokens(script).into_iter().filter(|t| is_html(t)));
        let globs = script
            .split_whitespace()
            .map(|word| {
                word.trim_matches(['"', '\''])
                    .trim_start_matches("./")
                    .to_owned()
            })
            .filter(|word| word.contains('*') && is_html(word));
        pages.extend(
            config_matches(&ws.dir, &globs.collect::<Vec<_>>())
                .iter()
                .map(|path| rel_path(&ws.dir, path)),
        );
    }
    let named = script_configs(&ws.dir, &ws.manifest);
    let configs: BTreeSet<&PathBuf> = ws
        .plugins
        .iter()
        .flat_map(|plugin| &plugin.files)
        .chain(named.iter().map(|(_, path)| path))
        .collect();
    for path in configs {
        let Some(text) = crate::skipped::text_in_any_encoding(path) else {
            continue;
        };
        let near = path.parent().unwrap_or(&ws.dir);
        for page in tokens(&text).into_iter().filter(|t| is_html(t)) {
            let beside = rel_path(&ws.dir, Path::new(&absolute(near, &page)));
            pages.extend([page, beside]);
        }
    }
    pages.sort();
    pages.dedup();
    let mut found = Pages::default();
    for root in &roots {
        for page in &pages {
            let path = root.join(page.trim_start_matches('/'));
            let Some(text) = crate::skipped::text(&path) else {
                continue;
            };
            let dir = path.parent().unwrap_or(root);
            let page = html::page(&path, &text);
            if let Some(reason) = &page.broken {
                let reason = format!("a module in it does not parse: {reason}");
                crate::skipped::unchecked(&path, &reason);
            }
            found.code.extend(page.code);
            found.globs.extend(page.globs.iter().map(|glob| {
                let patterns: Vec<String> = glob
                    .iter()
                    .map(|pattern| {
                        let (sign, body) = pattern
                            .strip_prefix('!')
                            .map_or(("", pattern.as_str()), |rest| ("!", rest));
                        let path = body
                            .strip_prefix('/')
                            .map_or_else(|| absolute(dir, body), |rest| absolute(root, rest));
                        format!("{sign}{}", rel_path(root_dir, Path::new(&path)))
                    })
                    .collect();
                Patterns::new(&patterns)
            }));
            for script in page.scripts {
                let script = script.split(['?', '#']).next().unwrap_or(&script);
                let bases = script.strip_prefix('/').map_or_else(
                    || vec![dir.join(script)],
                    |rest| vec![root.join(rest), root.join("public").join(rest)],
                );
                found.scripts.extend(
                    bases
                        .into_iter()
                        .filter(|p| p.is_file() && is_script(p))
                        .filter_map(|p| dunce::canonicalize(p).ok()),
                );
            }
        }
    }
    found
}

fn is_html(token: &str) -> bool {
    Path::new(token)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '@' | '/' | '.' | '-' | '_')))
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

const NODE_TESTS: [&str; 4] = [
    "**/*{.,-,_}test.{cjs,mjs,js,cts,mts,ts}",
    "**/test-*.{cjs,mjs,js,cts,mts,ts}",
    "**/test.{cjs,mjs,js,cts,mts,ts}",
    "**/test/**/*.{cjs,mjs,js,cts,mts,ts}",
];

fn runs_tests(manifest: &Json, runners: &[&str], tests: &str) -> bool {
    manifest
        .get("scripts")
        .and_then(Json::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(_, script)| script.as_str())
        .flat_map(|script| script.split(['&', '|', ';']))
        .any(|command| {
            let mut words = command.split_whitespace();
            words.any(|word| runners.contains(&word)) && words.any(|word| word == tests)
        })
}

fn workflow_scripts(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let patterns = ["workflows/*.{yml,yaml}", "actions/**/action.{yml,yaml}"];
    for path in config_matches(&root.join(".github"), &patterns.map(str::to_owned)) {
        let Some(text) = crate::skipped::text(&path) else {
            continue;
        };
        let value = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text);
        let Some(value) = crate::skipped::parsed(&path, &text, value) else {
            continue;
        };
        let mut runs = Runs::new();
        yaml_runs(&value, None, &mut runs);
        out.extend(commands(runs));
    }
    out
}

type Runs = Vec<(Option<String>, String)>;

fn yaml_runs(value: &serde_yaml_ng::Value, folder: Option<&str>, out: &mut Runs) {
    const FOLDER: &str = "working-directory";
    match value {
        serde_yaml_ng::Value::Mapping(map) => {
            let folder = map
                .get(FOLDER)
                .or_else(|| map.get("defaults")?.get("run")?.get(FOLDER))
                .and_then(serde_yaml_ng::Value::as_str)
                .or(folder);
            for (k, v) in map {
                if k.as_str() == Some("run")
                    && let Some(s) = v.as_str()
                {
                    out.push((folder.map(str::to_owned), s.to_owned()));
                } else {
                    yaml_runs(v, folder, out);
                }
            }
        }
        serde_yaml_ng::Value::Sequence(items) => {
            for item in items {
                yaml_runs(item, folder, out);
            }
        }
        _ => {}
    }
}

fn commands(runs: Runs) -> impl Iterator<Item = String> {
    runs.into_iter().map(|(folder, run)| {
        folder
            .map(|folder| {
                ["${{ github.workspace }}/", "${{github.workspace}}/"]
                    .into_iter()
                    .fold(folder, |folder, top| folder.replace(top, ""))
            })
            .and_then(|folder| {
                let quote = ['\'', '"']
                    .into_iter()
                    .find(|quote| !folder.contains(*quote))?;
                Some(format!("cd {quote}{folder}{quote}\n{run}"))
            })
            .unwrap_or(run)
    })
}

const COMPILERS: &[&str] = &[
    "@mdx-js/esbuild",
    "@mdx-js/loader",
    "@mdx-js/mdx",
    "@mdx-js/node-loader",
    "@mdx-js/preact",
    "@mdx-js/react",
    "@mdx-js/rollup",
    "@mdx-js/vue",
    "less",
    "node-sass",
    "remark-mdx",
    "sass",
    "sass-embedded",
    "stylus",
];

fn hook_scripts(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for entry in rasp_write::own_folder(&root.join(".husky")) {
        let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        if !is_hidden
            && entry.file_type().is_ok_and(|t| !t.is_dir())
            && let Some(text) = crate::skipped::text_in_any_encoding(&entry.path())
        {
            out.push(text);
        }
    }
    for name in [
        "lefthook.yml",
        "lefthook.yaml",
        ".lefthook.yml",
        "lefthook-local.yml",
    ] {
        let path = root.join(name);
        if let Some(text) = crate::skipped::text(&path)
            && let value = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text)
            && let Some(value) = crate::skipped::parsed(&path, &text, value)
        {
            let mut runs = Runs::new();
            yaml_runs(&value, None, &mut runs);
            out.extend(commands(runs));
        }
    }
    out
}

type Parsed = (
    PathBuf,
    Module,
    Vec<(Target, Option<PathBuf>)>,
    Vec<(Target, Option<PathBuf>)>,
);

const ALIAS_FILES: usize = 32;

const VUE_COMPILERS: &[&str] = &["vue", "nuxt", "unplugin-vue", "@vitejs/plugin-vue"];

const SHARED: &[&str] = &["jest", "rollup", "rspack", "vite", "vitest", "webpack"];

fn shared_configs(ws: &Ws) -> Vec<(&str, PathBuf)> {
    let named = script_configs(&ws.dir, &ws.manifest);
    let mut out = Vec::new();
    for plugin in &ws.plugins {
        if !SHARED.contains(&plugin.name.as_str()) {
            continue;
        }
        let own: Vec<PathBuf> = named
            .iter()
            .filter(|(binary, _)| *binary == plugin.name)
            .map(|(_, path)| path)
            .chain(&plugin.files)
            .filter(|path| is_script(path))
            .cloned()
            .collect();
        let count = own.len();
        let shared = with_imports(own, &ws.dir).into_iter().skip(count);
        let shared = shared.filter(|path| {
            let rel = rel_path(&ws.dir, path).to_ascii_lowercase();
            rel.contains("config") || SHARED.iter().any(|name| rel.contains(name))
        });
        out.extend(shared.map(|path| (plugin.name.as_str(), path)));
    }
    out
}

fn packaged_configs(ws: &Ws, root: &Path) -> Vec<PathBuf> {
    let own = ws
        .plugins
        .iter()
        .filter(|plugin| plugin.name == "eslint")
        .flat_map(|plugin| &plugin.files)
        .filter(|path| is_script(path));
    let mut out = Vec::new();
    for path in own {
        let source = crate::skipped::text(path).unwrap_or_default();
        for import in parse::parse(path, &source, false).imports {
            if import.specifier.starts_with('.') || package_name(&import.specifier).is_none() {
                continue;
            }
            for folder in [&ws.dir, root] {
                let installed = source_candidates(&folder.join("node_modules"), &import.specifier);
                out.extend(installed.into_iter().find(|path| is_script(path)));
            }
        }
    }
    out
}

fn alias_sources(ws: &Ws) -> Vec<PathBuf> {
    let near = ws.plugins.iter().flat_map(|plugin| {
        let near: Vec<&String> = plugin.config.iter().filter(|p| !p.contains("**")).collect();
        let near = Patterns::new(&near);
        let files = plugin.files.iter().cloned();
        files.filter(move |path| near.matches(&rel_path(&ws.dir, path)))
    });
    let named = script_configs(&ws.dir, &ws.manifest);
    let mut files: Vec<PathBuf> = Vec::new();
    for path in near.chain(named.into_iter().map(|(_, path)| path)) {
        if is_script(&path) && !files.contains(&path) {
            files.push(path);
        }
    }
    with_imports(files, &ws.dir)
}

fn with_imports(mut files: Vec<PathBuf>, folder: &Path) -> Vec<PathBuf> {
    let mut at = 0;
    while let Some(path) = files.get(at).cloned() {
        at += 1;
        let source = crate::skipped::text(&path).unwrap_or_default();
        let dir = path.parent().unwrap_or(folder);
        let module = parse::parse(&path, &source, false);
        let imported = module.imports.into_iter().map(|import| import.specifier);
        let passed = module.reexports.into_iter().map(|export| export.specifier);
        for specifier in imported.chain(passed) {
            if files.len() >= ALIAS_FILES || !specifier.starts_with('.') {
                continue;
            }
            for path in source_candidates(dir, &specifier) {
                if is_script(&path) && !files.contains(&path) {
                    files.push(path);
                }
            }
        }
    }
    files
}

fn config_aliases(ws: &Ws) -> Vec<alias::Mapping> {
    let mut out = Vec::new();
    if ws
        .plugins
        .iter()
        .any(|plugin| HTML_PLUGINS.contains(&plugin.name.as_str()))
    {
        out.extend(
            vite_roots(ws)
                .iter()
                .map(|root| alias::Mapping::new(root, "/*", &["*".to_owned()])),
        );
    }
    for path in &alias_sources(ws) {
        let dir = path.parent().unwrap_or(&ws.dir);
        let source = crate::skipped::text(path).unwrap_or_default();
        for (key, target) in parse::config_aliases(path, &source) {
            let key = key.trim_end_matches("/*").trim_end_matches('/');
            let target = target
                .trim_start_matches('/')
                .trim_end_matches("/*")
                .trim_end_matches('/');
            let targets = |suffix: &str| {
                [dir, ws.dir.as_path()].map(|base| absolute(base, &format!("{target}{suffix}")))
            };
            if let Some(exact) = key.strip_suffix('$') {
                out.push(alias::Mapping::new(&ws.dir, exact, &targets("")));
            } else if !key.is_empty() {
                out.push(alias::Mapping::new(&ws.dir, key, &targets("")));
                out.push(alias::Mapping::new(
                    &ws.dir,
                    &format!("{key}/*"),
                    &targets("/*"),
                ));
            }
        }
    }
    out
}

fn is_tsconfig(name: &str) -> bool {
    (name.starts_with("tsconfig") || name.starts_with("jsconfig"))
        && Path::new(name).extension().is_some_and(|ext| ext == "json")
}

fn tsconfig_refs(dir: &Path, tsconfigs: &[PathBuf]) -> Vec<String> {
    let mut out = Vec::new();
    for path in tsconfigs {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let is_template = name
            .split(['.', '-', '_'])
            .any(|word| ["template", "sample", "example"].contains(&word));
        if !is_template
            && path.parent() == Some(dir)
            && let Some(text) = crate::skipped::text(path)
        {
            drop(tsconfig::parsed(path, &text));
        }
        for value in tsconfig::chain(path) {
            match value.get("extends") {
                Some(Json::String(s)) => out.push(s.clone()),
                Some(Json::Array(items)) => {
                    out.extend(items.iter().filter_map(|v| v.as_str().map(str::to_owned)));
                }
                _ => {}
            }
            let options = value.get("compilerOptions");
            if options.and_then(|o| o.get("importHelpers")) == Some(&Json::Bool(true)) {
                out.push("tslib".to_owned());
            }
            if let Some(Json::Array(types)) = options.and_then(|o| o.get("types")) {
                for t in types.iter().filter_map(Json::as_str) {
                    out.push(t.to_owned());
                    out.push(types_package(t.split('/').next().unwrap_or(t)));
                }
            }
            if let Some(Json::String(source)) = options.and_then(|o| o.get("jsxImportSource")) {
                out.push(source.clone());
            }
            if let Some(Json::Array(plugins)) = options.and_then(|o| o.get("plugins")) {
                out.extend(
                    plugins
                        .iter()
                        .filter_map(|p| p.get("name").and_then(Json::as_str).map(str::to_owned)),
                );
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn vitest_projects(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in files.iter().filter(|path| is_script(path)) {
        let text = crate::skipped::text(path).unwrap_or_default();
        let config = parse::config_object(path, &text).unwrap_or_default();
        let projects = ["/test/projects", "/test/workspace", ""]
            .iter()
            .find_map(|key| config.pointer(key).and_then(Json::as_array));
        let named = projects.into_iter().flatten().filter_map(Json::as_str);
        let patterns: Vec<String> = named
            .map(|name| name.trim_start_matches("./").trim_end_matches('/'))
            .map(|name| {
                if is_script(Path::new(name)) {
                    name.to_owned()
                } else {
                    format!("{name}/{{vitest,vite}}.config.{DEFAULT_EXTENSIONS}")
                }
            })
            .collect();
        if let Some(dir) = path.parent().filter(|_| !patterns.is_empty()) {
            out.extend(config_matches(dir, &patterns));
        }
    }
    out
}

fn candidates(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let value = value.trim();
    let value = value
        .rsplit_once("node_modules/")
        .map_or(value, |(_, rest)| rest);
    if value.is_empty() || value.len() > 214 || value.contains(' ') {
        return out;
    }
    if let Some(name) = package_name(value.trim_start_matches("module:")) {
        out.push(name);
    }
    let name = value.strip_prefix("plugin:").unwrap_or(value);
    let name = name.split(['/', ':']).next().unwrap_or(name);
    if value.starts_with("eslint:") {
        out.push("eslint".to_owned());
    }
    if value.starts_with('@') {
        if let Some((scope, rest)) = value.split_once('/') {
            let rest = rest.split('/').next().unwrap_or(rest);
            for prefix in [
                "plugin-",
                "preset-",
                "eslint-config-",
                "eslint-plugin-",
                "prettier-plugin-",
                "stylelint-config-",
                "babel-plugin-",
                "babel-preset-",
            ] {
                out.push(format!("{scope}/{prefix}{rest}"));
            }
        }
        if let Some(scope) = value.split('/').next() {
            out.push(format!("{scope}/eslint-config"));
            out.push(format!("{scope}/eslint-plugin"));
        }
    } else if !name.is_empty() {
        for prefix in [
            "eslint-config-",
            "eslint-plugin-",
            "prettier-plugin-",
            "stylelint-config-",
            "babel-plugin-",
            "babel-preset-",
            "jest-environment-",
            "@babel/plugin-",
            "@babel/preset-",
            "postcss-",
            "@commitlint/config-",
            "remark-",
            "rehype-",
        ] {
            out.push(format!("{prefix}{name}"));
        }
    }
    out
}

fn flat_routes(folder: &Path, deep: bool) -> Vec<PathBuf> {
    let mut files = project_files(folder, &HashSet::new()).own;
    files.retain(|path| {
        let inside = path.strip_prefix(folder).unwrap_or(path);
        let named = path
            .file_stem()
            .is_some_and(|stem| stem == "route" || stem == "index");
        match inside.components().count() {
            1 => true,
            2 => deep || named,
            _ => deep,
        }
    });
    files
}

fn routed_files(dir: &Path) -> Vec<PathBuf> {
    let root_directory = expression(r#"rootDirectory["']?\s*:\s*["'`]([^"'`]+)["'`]"#);
    let app = expression(r#"appDirectory["']?\s*:\s*["']([^"']+)["']"#)
        .and_then(|pattern| {
            config_matches(
                dir,
                &["react-router.config.{js,jsx,ts,tsx,mjs,mts}".to_owned()],
            )
            .iter()
            .filter_map(|path| crate::skipped::text(path))
            .find_map(|text| Some(pattern.captures(&text)?.get(1)?.as_str().to_owned()))
        })
        .unwrap_or_else(|| "app".to_owned());
    let app = PathBuf::from(absolute(dir, &app));
    let scripts = |name: &str| {
        ["js", "jsx", "ts", "tsx", "mjs", "mts"]
            .map(|ext| app.join(format!("{name}.{ext}")))
            .into_iter()
            .filter(|path| path.is_file())
            .collect::<Vec<_>>()
    };
    let mut files = scripts("routes");
    if files.is_empty() {
        return Vec::new();
    }
    let mut folders = vec![app.clone()];
    let mut names: Vec<String> = Vec::new();
    let mut out = files.clone();
    out.extend(
        ["root", "entry.client", "entry.server"]
            .iter()
            .flat_map(|name| scripts(name)),
    );
    let mut at = 0;
    while let Some(routes) = files.get(at).cloned() {
        at += 1;
        let source = crate::skipped::text(&routes).unwrap_or_default();
        if source.contains("flatRoutes") {
            let listed = root_directory
                .iter()
                .flat_map(|pattern| pattern.captures_iter(&source))
                .filter_map(|found| Some(absolute(&app, found.get(1)?.as_str())));
            for folder in listed.chain([absolute(&app, "routes")]) {
                let folder = Path::new(&folder);
                if folder.is_dir() && folder.starts_with(&app) {
                    out.extend(flat_routes(folder, folder != app));
                }
            }
        }
        let module = parse::parse(&routes, &source, true);
        let near = routes.parent().unwrap_or(&app);
        for import in &module.imports {
            if files.len() < ALIAS_FILES && import.specifier.starts_with('.') {
                for path in source_candidates(near, &import.specifier) {
                    if is_script(&path) && !files.contains(&path) {
                        files.push(path);
                    }
                }
            }
        }
        for name in module.strings {
            let name = name.trim_start_matches("./").trim_matches('/').to_owned();
            if name.is_empty() {
                continue;
            }
            for base in [dir, app.as_path()] {
                let folder = PathBuf::from(absolute(base, &name));
                if folder.starts_with(&app) && folder.is_dir() && !folders.contains(&folder) {
                    folders.push(folder);
                }
            }
            names.push(name);
        }
    }
    for folder in &folders {
        out.extend(
            names
                .iter()
                .map(|name| PathBuf::from(absolute(folder, name)))
                .filter(|path| path.is_file()),
        );
    }
    out.retain(|path| is_script(path));
    out
}

struct Deputy<'w> {
    workspaces: &'w mut [Ws],
    names: BTreeSet<String>,
    strict: bool,
}

impl Deputy<'_> {
    fn chain(&self, ws: usize) -> Vec<usize> {
        let mut chain = vec![ws];
        if !self.strict
            && let Some(w) = self.workspaces.get(ws)
        {
            chain.extend(w.ancestors.iter().copied());
        }
        chain
    }

    fn listed(&self, ws: usize, package: &str) -> bool {
        self.workspaces
            .get(ws)
            .is_some_and(|w| w.all.contains(package))
    }

    fn reference(&mut self, ws: usize, package: &str) {
        if let Some(w) = self.workspaces.get_mut(ws) {
            _ = w.referenced.insert(package.to_owned());
        }
    }

    fn soft(&mut self, ws: usize, package: &str) {
        let chain = self.chain(ws);
        if let Some(found) = chain.iter().find(|w| self.listed(**w, package)) {
            self.reference(*found, package);
        }
    }

    fn external(
        &mut self,
        ws: usize,
        package: &str,
        specifier: &str,
        type_only: bool,
        resolved: bool,
    ) -> bool {
        if is_builtin(specifier) || RUNTIMES.contains(&package) {
            return true;
        }
        let Some(w) = self.workspaces.get(ws) else {
            return true;
        };
        if w.name == package {
            return true;
        }
        let chain = self.chain(ws);
        let closest = chain.iter().copied().find(|c| self.listed(*c, package));
        let types = (!package.starts_with("@types/")).then(|| types_package(package));
        let closest_types = types
            .as_ref()
            .and_then(|t| chain.iter().copied().find(|c| self.listed(*c, t)));
        if let (Some(ct), Some(t)) = (closest_types, &types)
            && !self
                .workspaces
                .get(ct)
                .is_some_and(|w| w.has_types.contains(package))
        {
            self.reference(ct, t);
        }
        if let Some(c) = closest {
            self.reference(c, package);
            return true;
        }
        if closest_types.is_some() && type_only {
            return true;
        }
        let w = self.workspaces.get(ws);
        if w.is_some_and(|w| w.engines.contains(package)) {
            return true;
        }
        if !self.strict && self.names.contains(package) && w.is_some_and(|w| w.private) {
            self.reference(ws, package);
            return true;
        }
        if !self.strict && resolved {
            for c in &chain {
                let hosted = self.workspaces.get(*c).is_some_and(|w| {
                    w.hosts
                        .get(package)
                        .is_some_and(|hosts| hosts.iter().any(|h| w.all.contains(h)))
                });
                if hosted {
                    self.reference(*c, package);
                    return true;
                }
            }
        }
        self.reference(ws, package);
        false
    }

    fn anywhere(&mut self, name: &str) {
        for ws in 0..self.workspaces.len() {
            _ = self.binary(ws, name);
            self.soft(ws, name);
        }
    }

    fn hold(&mut self, ws: usize, binary: &str) {
        if plugins::GLOBAL_BINARIES.contains(binary) {
            return;
        }
        for c in self.chain(ws) {
            if let Some(w) = self.workspaces.get_mut(c) {
                w.held = true;
            }
        }
    }

    fn binary(&mut self, ws: usize, binary: &str) -> bool {
        let chain = self.chain(ws);
        for c in &chain {
            let packages = self
                .workspaces
                .get(*c)
                .and_then(|w| w.binaries.get(binary))
                .cloned();
            if let Some(packages) = packages {
                for package in packages {
                    self.reference(*c, &package);
                }
                return true;
            }
        }
        false
    }
}

fn is_referenced(ws: &Ws, dependency: &str, visited: &mut BTreeSet<String>) -> bool {
    if ws.referenced.contains(dependency) {
        return true;
    }
    if !visited.insert(dependency.to_owned()) {
        return false;
    }
    if let Some(typed) = from_types_package(dependency) {
        if DEFINITELY_TYPED_IGNORED.contains(&typed.as_str()) {
            return true;
        }
        if ws.has_types.contains(&typed) {
            return false;
        }
        let hosts: Vec<String> = ws
            .hosts
            .get(dependency)
            .into_iter()
            .chain(ws.hosts.get(&typed))
            .flatten()
            .cloned()
            .collect();
        if !hosts.is_empty() {
            return hosts.iter().any(|h| is_referenced(ws, h, visited));
        }
        return ws.referenced.contains(dependency) && ws.referenced.contains(&typed);
    }
    let hosts: Vec<String> = ws
        .hosts
        .get(dependency)
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    hosts.iter().any(|h| is_referenced(ws, h, visited))
}

fn condition_twins(workspaces: &[Ws]) -> HashMap<PathBuf, BTreeSet<PathBuf>> {
    let mut out: HashMap<PathBuf, BTreeSet<PathBuf>> = HashMap::new();
    let imports = workspaces.iter().filter_map(|ws| {
        let imports = ws.manifest.get("imports")?.as_object()?;
        Some(imports.values().map(move |value| (ws, value)))
    });
    for (ws, value) in imports.flatten() {
        let mut names = Vec::new();
        value_strings(value, &mut names);
        let files: BTreeSet<PathBuf> = names
            .iter()
            .filter(|name| name.starts_with('.'))
            .flat_map(|name| source_candidates(&ws.dir, name))
            .filter(|path| is_script(path))
            .collect();
        for file in &files {
            let others = files.iter().filter(|other| *other != file).cloned();
            out.entry(file.clone()).or_default().extend(others);
        }
    }
    out
}

fn is_type_export(nodes: &[Node], file: usize, name: &str, depth: u8) -> bool {
    let Some(node) = nodes.get(file).filter(|_| depth < REEXPORTS) else {
        return false;
    };
    if let Some(export) = node.module.exports.iter().find(|e| e.name == name) {
        return export.kind.is_type() || export.kind == ExportKind::Enum;
    }
    let targets = node.module.reexports.iter().zip(&node.reexport_targets);
    targets.into_iter().any(|(reexport, target)| {
        let name = match &reexport.kind {
            ReExportKind::Named { imported, exported } if exported == name => imported,
            ReExportKind::Star => name,
            _ => return false,
        };
        matches!(target, Target::File(to) if is_type_export(nodes, *to, name, depth + 1))
    })
}

const REEXPORTS: u8 = 20;

struct Kept<'a, 'g> {
    graph: &'a Graph<'g>,
    names: HashSet<(usize, String)>,
    whole: HashSet<usize>,
}

impl Kept<'_, '_> {
    fn name(&mut self, target: &Target, name: &str) {
        let Target::File(to) = *target else {
            return;
        };
        let graph = self.graph;
        let Some(node) = graph.nodes.get(to) else {
            return;
        };
        if !self.names.insert((to, name.to_owned())) {
            return;
        }
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            match &reexport.kind {
                ReExportKind::Named { imported, exported } if exported == name => {
                    self.name(target, imported);
                }
                ReExportKind::Namespace { exported } if exported == name => self.all(target),
                ReExportKind::Star => self.name(target, name),
                _ => {}
            }
        }
    }

    fn all(&mut self, target: &Target) {
        let Target::File(to) = *target else {
            return;
        };
        let graph = self.graph;
        let Some(node) = graph.nodes.get(to).filter(|_| self.whole.insert(to)) else {
            return;
        };
        for export in &node.module.exports {
            self.name(target, &export.name);
        }
        for (reexport, next) in node.module.reexports.iter().zip(&node.reexport_targets) {
            match &reexport.kind {
                ReExportKind::Named { exported, .. } | ReExportKind::Namespace { exported } => {
                    self.name(target, exported);
                }
                ReExportKind::Star => self.all(next),
            }
        }
    }
}

fn kept_exports(graph: &Graph<'_>, from: usize) -> HashSet<(PathBuf, String)> {
    let mut kept = Kept {
        graph,
        names: HashSet::new(),
        whole: HashSet::new(),
    };
    for node in &graph.nodes {
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            if let ReExportKind::Named { imported, .. } = &reexport.kind {
                kept.name(target, imported);
            }
        }
    }
    for node in graph.nodes.get(from..).unwrap_or_default() {
        for (import, target) in node.module.imports.iter().zip(&node.import_targets) {
            for binding in &import.names {
                kept.name(target, &binding.name);
            }
            if import.all {
                kept.all(target);
            }
        }
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            if !matches!(reexport.kind, ReExportKind::Named { .. }) {
                kept.all(target);
            }
        }
    }
    let named = |(at, name): (usize, String)| {
        let node = graph.nodes.get(at)?;
        Some((node.path.clone(), name))
    };
    kept.names.into_iter().filter_map(named).collect()
}

fn declares_globals(path: &Path) -> bool {
    let source = crate::skipped::text(path).unwrap_or_default();
    let _reading = rasp_crash::reading(crate::deadcode::ENGINE, path);
    is_ambient(&parse::parse(path, &source, false), &source)
}

fn is_ambient(module: &Module, source: &str) -> bool {
    let assigned = |export: &parse::Export| export.public && export.name == "default";
    (module.exports.iter().all(assigned) && module.reexports.is_empty())
        || source.contains("declare global")
        || source.contains("declare module")
}

#[derive(Debug, Default)]
struct Inputs {
    entries: BTreeSet<PathBuf>,
    string_files: HashSet<PathBuf>,
    config_texts: Vec<(usize, String)>,
    config_patterns: Vec<Patterns>,
    ws_scripts: Vec<(usize, String, bool)>,
    project: BTreeSet<PathBuf>,
}

#[expect(clippy::too_many_lines, reason = "the analysis is one pipeline")]
pub(crate) fn analyze(root: &Path, options: &Options) -> Result<Analysis> {
    let mut config = config::load(root, options.config.as_deref())?;
    let mut workspaces = discover_workspaces(root, &config);
    config.unread.extend(own::left_in(
        root,
        workspaces.iter().map(|ws| ws.dir.clone()),
    ));
    if workspaces.is_empty() {
        return Ok(Analysis {
            has_workspace: options.workspace.is_none(),
            unread: config.unread,
            ..Analysis::default()
        });
    }
    let root_tests = workspaces
        .first()
        .is_some_and(|w| runs_tests(&w.manifest, &["node"], "--test"));
    let production = options.production;
    let root_deps: BTreeSet<String> = workspaces.first().map_or_default(|w| w.all.clone());
    let mut lock = binaries::load(root);
    for ws in &workspaces {
        let known = binaries::from_json(&ws.name, &ws.manifest);
        drop(lock.insert(ws.name.clone(), known));
    }
    workspaces
        .par_iter_mut()
        .enumerate()
        .for_each(|(index, ws)| {
            install_metadata(ws, root, production, &lock);
            let mut deps = ws.all.clone();
            if index != 0 {
                deps.extend(root_deps.iter().cloned());
            }
            ws.plugins = plugins::enabled(&deps, &ws.scope.plugins, &ws.dir, root, ws.rel == ".");
            let lists: Vec<&[String]> = ws.plugins.iter().map(|p| p.config.as_slice()).collect();
            let found = find_configs(&ws.dir, &lists, true);
            for (plugin, files) in ws.plugins.iter_mut().zip(found) {
                plugin.files = files;
                if matches!(plugin.name.as_str(), "vite" | "vitest") {
                    let projects = vitest_projects(&plugin.files);
                    plugin.files.extend(projects);
                }
                let settings: Vec<Json> = plugin
                    .files
                    .iter()
                    .filter(|path| is_script(path))
                    .filter_map(|path| {
                        let text = crate::skipped::text(path)?;
                        parse::config_object(path, &text)
                    })
                    .collect();
                plugin.move_sources(&ws.dir, &settings);
                ws.scope
                    .ignore_dependencies
                    .extend(plugin.ignore_dependencies.iter().cloned());
                ws.scope
                    .ignore_unresolved
                    .extend(plugin.ignore_unresolved.iter().cloned());
            }
            if ws.plugins.iter().any(|p| p.name == "rails-importmap") {
                ws.scope
                    .ignore_dependencies
                    .extend(plugins::pinned_names(&ws.dir));
            }
            let mut entry: Vec<String> = ws.scope.entry.clone().map_or_else(
                || {
                    vec![
                        format!("{{index,cli,main}}.{DEFAULT_EXTENSIONS}!"),
                        format!("src/{{index,cli,main}}.{DEFAULT_EXTENSIONS}!"),
                    ]
                },
                |e| {
                    e.into_iter()
                        .map(|p| {
                            if production {
                                p
                            } else {
                                p.trim_end_matches('!').to_owned()
                            }
                        })
                        .collect()
                },
            );
            if production && ws.scope.entry.is_some() && entry.iter().all(|e| !e.ends_with('!')) {
                entry = entry.into_iter().map(|e| format!("{e}!")).collect();
            }
            ws.entry = vec![Patterns::new(&expand(&entry, production))];
            let mut project = ws.scope.project.clone().map_or_else(
                || vec![format!("**/*.{DEFAULT_EXTENSIONS}")],
                |p| expand(&p, false),
            );
            let sources = site_roots(&ws.manifest);
            for plugin in &ws.plugins {
                let mut patterns = Patterns::new(&plugin.production);
                if production {
                    for pattern in &plugin.entry {
                        ws.dev_only.add(pattern);
                    }
                } else {
                    for pattern in &plugin.entry {
                        patterns.add(pattern);
                    }
                    if plugin.name == "vitepress" {
                        for source in &sources {
                            for pattern in &plugin.entry {
                                patterns.add(&format!("{source}/{pattern}"));
                            }
                        }
                    }
                }
                ws.entry.push(patterns);
                project.extend(plugin.project.iter().cloned());
                match plugin.name.as_str() {
                    "vue" | "nuxt"
                        if VUE_COMPILERS
                            .iter()
                            .any(|name| ws.deps.iter().chain(&ws.dev).any(|dep| dep == name)) =>
                    {
                        project.push("**/*.vue".to_owned());
                    }
                    "svelte" | "sveltekit" => project.push("**/*.svelte".to_owned()),
                    "astro" => {
                        project.push("**/*.astro".to_owned());
                        project.push("**/*.mdx".to_owned());
                    }
                    "mdx" | "next-mdx" | "docusaurus" | "storybook" => {
                        project.push("**/*.mdx".to_owned());
                    }
                    _ => {}
                }
            }
            let node = ws.plugins.iter().any(|plugin| plugin.name == "node");
            if node && (root_tests || runs_tests(&ws.manifest, &["node"], "--test"))
                || runs_tests(&ws.manifest, &["tsx"], "--test")
            {
                if production {
                    for pattern in NODE_TESTS {
                        ws.dev_only.add(pattern);
                    }
                } else {
                    ws.entry.push(Patterns::new(&NODE_TESTS.map(str::to_owned)));
                }
            }
            ws.project = Patterns::new(&project);
            ws.ignore = Patterns::new(&ws.scope.ignore);
        });
    let root_ignore = Patterns::new(&config.root.ignore);
    let folders = Folders {
        workspaces: Dirs::of(&workspaces),
        ..Folders::default()
    };
    let owned_dirs: HashSet<PathBuf> = workspaces.iter().map(|w| w.dir.clone()).collect();
    let Files {
        own: all_files,
        apart,
        separate,
        tsconfigs: all_tsconfigs,
        manifests: all_manifests,
    } = project_files(root, &owned_dirs);
    let mut owned: Vec<Vec<(PathBuf, String)>> = vec![Vec::new(); workspaces.len()];
    let ignored = ignored_workspaces(root, &config);
    let looked_at = owned_dirs.iter().chain(&ignored).cloned().collect();
    for file in all_files {
        if let Some(ws) = folders.owner(&file)
            && let (Some(ws), Some(list)) = (workspaces.get(ws), owned.get_mut(ws))
            && !ignored
                .iter()
                .any(|gone| file.starts_with(gone) && !ws.dir.starts_with(gone))
        {
            let rel = rel_path(&ws.dir, &file);
            list.push((file, rel));
        }
    }

    let mut tsconfigs: Vec<Vec<PathBuf>> = vec![Vec::new(); workspaces.len()];
    for path in all_tsconfigs {
        if let Some(list) = folders.owner(&path).and_then(|ws| tsconfigs.get_mut(ws)) {
            list.push(path);
        }
    }

    let root_php = pages::served_by_php(root);
    let php: Vec<bool> = workspaces
        .iter()
        .map(|ws| root_php || pages::served_by_php(&ws.dir))
        .collect();
    let pages = if php.contains(&true) {
        pages::Pages::read(root)
    } else {
        pages::Pages::default()
    };
    let is_module = |path: &Path| {
        crate::skipped::text(path).is_some_and(|source| parse::is_module(path, &source))
    };

    let used_by_files: Vec<BTreeSet<&str>> = workspaces
        .iter()
        .zip(&owned)
        .map(|(ws, files)| binaries::used_by_files(&ws.dir, files))
        .collect();
    let mut entries: BTreeSet<PathBuf> = BTreeSet::new();
    let mut string_files: HashSet<PathBuf> = HashSet::new();
    let mut config_texts: Vec<(usize, String)> = Vec::new();
    let mut config_patterns: Vec<Patterns> = Vec::new();
    let mut ws_scripts: Vec<(usize, String, bool)> = Vec::new();
    let layouts: Vec<exports::Layout> = workspaces
        .par_iter()
        .map(|ws| exports::Layout::read(&ws.dir))
        .collect();
    let mut project_sets: Vec<BTreeSet<PathBuf>> = Vec::with_capacity(workspaces.len());
    entries.extend(
        config
            .file
            .iter()
            .filter(|path| is_script(path) && path.starts_with(root))
            .cloned(),
    );
    let given = entries.clone();
    let inputs = |((index, ws), layout): ((usize, &Ws), &exports::Layout)| {
        let Inputs {
            mut entries,
            mut string_files,
            mut config_texts,
            mut config_patterns,
            mut ws_scripts,
            mut project,
        } = Inputs::default();
        let files = owned.get(index).map_or_default(Vec::as_slice);
        for (path, rel) in files {
            if ws.entry.iter().any(|p| p.matches(rel))
                || (php.get(index) == Some(&true) && pages.name(rel) && is_module(path))
            {
                _ = entries.insert(path.clone());
            }
            if ws.project.matches(rel)
                && (!ws.dev_only.matches(rel) || entries.contains(path) || given.contains(path))
            {
                _ = project.insert(path.clone());
            }
        }
        if ws
            .plugins
            .iter()
            .any(|plugin| plugin.name == "react-router")
        {
            entries.extend(routed_files(&ws.dir));
        }
        if ws.plugins.iter().any(|plugin| plugin.name == "vitepress") {
            let (files, packages) = page_references(&ws.dir);
            config_texts.extend(packages.into_iter().map(|package| (index, package)));
            for file in files {
                let parent = file.parent().unwrap_or(&ws.dir);
                let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
                entries.extend(
                    source_candidates(parent, name)
                        .into_iter()
                        .filter(|path| is_script(path)),
                );
            }
        }
        for entry in manifest_entries(&ws.manifest) {
            let found = if entry.contains('*') {
                let hidden = exports::hidden_targets(&ws.manifest, &entry);
                exports::wildcard_entries(files, &entry, &hidden, layout)
            } else {
                let moved = layout.source_of(&entry);
                [moved, Some(entry)]
                    .into_iter()
                    .flatten()
                    .map(|entry| source_candidates(&ws.dir, &entry))
                    .find(|found| !found.is_empty())
                    .unwrap_or_default()
            };
            for path in found {
                if is_script(&path) {
                    _ = entries.insert(path);
                }
            }
        }
        if let Some(included) = tsconfig::included(root, &ws.dir) {
            entries.extend(
                files
                    .iter()
                    .filter(|(path, _)| is_declaration(path))
                    .filter(|(path, _)| included.matches(&rel_path(root, path)))
                    .map(|(path, _)| path.clone()),
            );
        }
        if let Some(Json::Object(scripts)) = ws.manifest.get("scripts") {
            for (name, script) in scripts {
                if let Some(script) = script.as_str() {
                    let prod = matches!(
                        name.as_str(),
                        "start" | "build" | "postinstall" | "prepare" | "preinstall" | "install"
                    );
                    if !production || prod {
                        ws_scripts.push((index, script.to_owned(), true));
                    }
                }
            }
        }
        if let Some(Json::Object(hooks)) = ws.manifest.pointer("/husky/hooks") {
            config_texts.push((index, "husky".to_owned()));
            ws_scripts.extend(
                hooks
                    .values()
                    .filter_map(Json::as_str)
                    .map(|script| (index, script.to_owned(), true)),
            );
        }
        if index > 0
            && let Some(text) = crate::skipped::text(&ws.dir.join("mise.toml"))
        {
            config_texts.push((index, text));
        }
        if let Some(command) = ws.manifest.pointer("/typescript/contentMapper/exec") {
            let mut words = Vec::new();
            value_strings(command, &mut words);
            ws_scripts.push((index, words.join(" "), true));
        }
        for name in ["pre-commit", "pre-push"] {
            if ws.manifest.get(name).is_some() {
                config_texts.push((index, name.to_owned()));
            }
        }
        for (tool, scope) in [
            ("size-limit", "@size-limit/"),
            ("unplugin-icons", "@iconify-json/"),
        ] {
            if ws.all.contains(tool) {
                let named = ws.all.iter().filter(|name| name.starts_with(scope));
                config_texts.extend(named.map(|name| (index, name.clone())));
            }
        }
        if let Some(published) = ws.manifest.pointer("/publishConfig/exports") {
            let mut names = Vec::new();
            value_strings(published, &mut names);
            let names = names.iter().filter(|name| !name.contains('*'));
            let files = names.flat_map(|name| source_candidates(&ws.dir, name));
            entries.extend(files.filter(|path| is_script(path) && path.starts_with(root)));
        }
        if let Some(Json::Array(entries_named)) = ws.manifest.pointer("/preconstruct/entrypoints") {
            for name in entries_named.iter().filter_map(Json::as_str) {
                let files = source_candidates(&ws.dir.join("src"), name).into_iter();
                entries.extend(files.filter(|path| path.starts_with(root)));
            }
        }
        if let Some(seed) = ws.manifest.pointer("/prisma/seed").and_then(Json::as_str) {
            ws_scripts.push((index, seed.to_owned(), true));
        }
        for pointer in ["/config/commitizen", "/imports", "/oclif/plugins"] {
            if let Some(value) = ws.manifest.pointer(pointer) {
                let mut strings = Vec::new();
                value_strings(value, &mut strings);
                if pointer == "/config/commitizen" {
                    strings.push("commitizen".to_owned());
                }
                config_texts.extend(strings.into_iter().map(|text| {
                    let name = text.trim_start_matches("./");
                    let name = name.strip_prefix("node_modules/").unwrap_or(&text);
                    (index, name.to_owned())
                }));
            }
        }
        if let Some(toolkit) = ws.manifest.get("10up-toolkit") {
            let mut names = Vec::new();
            for key in ["entry", "moduleEntry"] {
                if let Some(value) = toolkit.get(key) {
                    collect_strings(value, &mut names);
                }
            }
            entries.extend(
                names
                    .iter()
                    .map(|name| PathBuf::from(absolute(&ws.dir, name)))
                    .filter(|path| is_script(path) && path.is_file()),
            );
        }
        let tasks = ws.manifest.get("wireit").and_then(Json::as_object);
        for command in tasks
            .into_iter()
            .flat_map(|tasks| tasks.values())
            .filter_map(|task| task.get("command")?.as_str())
        {
            ws_scripts.push((index, command.to_owned(), true));
        }
        if let Some(folders) = ws.manifest.pointer("/msw/workerDirectory") {
            let mut names = Vec::new();
            value_strings(folders, &mut names);
            let files = names
                .iter()
                .map(|name| Path::new(&absolute(&ws.dir, name)).join("mockServiceWorker.js"));
            entries.extend(files.filter(|path| path.starts_with(root) && path.is_file()));
        }
        if ws
            .plugins
            .iter()
            .any(|plugin| plugin.name == "electron-builder")
            && let Some(build) = ws.manifest.get("build")
        {
            let mut names = Vec::new();
            value_strings(build, &mut names);
            let files = names
                .iter()
                .map(|name| PathBuf::from(absolute(&ws.dir, name)));
            entries.extend(
                files.filter(|path| is_script(path) && path.starts_with(root) && path.is_file()),
            );
        }
        if ws.all.contains("prisma") {
            config_texts.push((index, "@prisma/client".to_owned()));
        }
        for hook in ["pre-commit", "@fastify/pre-commit"] {
            if ws.dir == root && ws.all.contains(hook) {
                config_texts.push((index, hook.to_owned()));
            }
        }
        for key in ["dependencies", "devDependencies", "optionalDependencies"] {
            let named = ws.manifest.get(key).and_then(Json::as_object);
            for target in named
                .into_iter()
                .flat_map(|named| named.values())
                .filter_map(|target| {
                    let target = target.as_str()?;
                    target
                        .strip_prefix("link:")
                        .or_else(|| target.strip_prefix("file:"))
                })
            {
                let found = source_candidates(&ws.dir, target);
                let found = found.into_iter().filter(|path| path.starts_with(root));
                entries.extend(found.filter(|path| is_script(path)));
            }
        }
        for key in RUNS_COMMANDS {
            if let Some(value) = ws.manifest.get(key) {
                let mut strings = Vec::new();
                value_strings(value, &mut strings);
                for script in strings {
                    ws_scripts.push((index, script, true));
                }
            }
        }
        for key in [
            "prettier",
            "eslintConfig",
            "stylelint",
            "babel",
            "jest",
            "postcss",
            "commitlint",
            "release",
            "remarkConfig",
            "ava",
            "mocha",
            "c8",
            "nyc",
            "xo",
        ] {
            if let Some(value) = ws.manifest.get(key) {
                let mut strings = Vec::new();
                collect_strings(value, &mut strings);
                config_texts.push((index, strings.join("\n")));
                if key == "release" {
                    let named = implied_dependencies("semantic-release", &value.to_string());
                    config_texts.extend(named.into_iter().map(|name| (index, name)));
                }
            }
        }
        let loaded = loaded_by_the_linter(&ws.dir);
        config_texts.extend(loaded.into_iter().map(|name| (index, name)));
        let named = script_configs(&ws.dir, &ws.manifest);
        for plugin in &ws.plugins {
            config_texts.extend(plugin.dependencies.iter().map(|d| (index, d.clone())));
            let named = named
                .iter()
                .filter(|(binary, path)| *binary == plugin.name && !plugin.files.contains(path))
                .map(|(_, path)| path);
            for path in plugin.files.iter().chain(named) {
                if path.file_name().is_some_and(|n| n != "package.json") {
                    let text = crate::skipped::text_in_any_encoding(path).unwrap_or_default();
                    config_texts.extend(
                        implied_dependencies(&plugin.name, &text)
                            .into_iter()
                            .map(|d| (index, d)),
                    );
                    if plugin.name == "karma" && !text.contains("plugins") {
                        let loaded = ws.all.iter().filter(|name| name.starts_with("karma-"));
                        config_texts.extend(loaded.map(|name| (index, name.clone())));
                    }
                    if plugin.name == "mocha" {
                        let settings = mocha_settings(path, &text).unwrap_or_default();
                        config_patterns.push(mocha_tests(root, &ws.dir, &settings));
                    }
                }
                if is_script(path) {
                    if RUNS_COMMANDS.contains(&plugin.name.as_str()) {
                        let source = crate::skipped::text_in_any_encoding(path).unwrap_or_default();
                        let strings = parse::parse(path, &source, true).strings;
                        ws_scripts.extend(strings.into_iter().map(|run| (index, run, false)));
                    }
                    let named = builds::named_by_plugin(&plugin.name, path, &ws.dir);
                    let is_read = named.as_ref().is_some_and(|(_, is_complete)| *is_complete);
                    entries.extend(named.map(|(files, _)| files).into_iter().flatten());
                    if !is_read {
                        let (files, patterns) = config_inputs(root, ws, &plugin.name, path);
                        entries.extend(files);
                        config_patterns.extend(patterns);
                    }
                    _ = string_files.insert(path.clone());
                    _ = entries.insert(path.clone());
                } else if path.file_name().is_some_and(|n| n != "package.json")
                    && let Some(text) = crate::skipped::text_in_any_encoding(path)
                {
                    entries.extend(json_scripts(&ws.dir, path, &text));
                    config_texts.push((index, text));
                }
            }
            for pattern in &plugin.entry {
                let base = base_dir(pattern);
                if !base.is_empty() && base == pattern.as_str() && !is_script(Path::new(base)) {
                    let path = ws.dir.join(base);
                    if let Some(text) = crate::skipped::text_in_any_encoding(&path) {
                        config_texts.push((index, text));
                    }
                }
            }
        }
        let (files, patterns) = manifest_inputs(root, ws);
        entries.extend(files);
        config_patterns.extend(patterns);
        for path in packaged_configs(ws, root) {
            let source = crate::skipped::text(&path).unwrap_or_default();
            let strings = parse::parse(&path, &source, true).strings;
            config_texts.extend(strings.into_iter().map(|text| (index, text)));
        }
        for (plugin, path) in shared_configs(ws) {
            let source = crate::skipped::text(&path).unwrap_or_default();
            let strings = parse::parse(&path, &source, true).strings;
            config_texts.extend(strings.into_iter().map(|text| (index, text)));
            _ = string_files.insert(path.clone());
            let (files, patterns) = config_inputs(root, ws, plugin, &path);
            entries.extend(files);
            config_patterns.extend(patterns);
        }
        let pages = html_entries(root, ws);
        entries.extend(pages.scripts);
        config_patterns.extend(pages.globs);
        config_texts.extend(pages.code.into_iter().map(|code| (index, code)));
        config_texts.extend(css_dependencies(&ws.dir).into_iter().map(|d| (index, d)));
        config_texts.extend(COMPILERS.iter().map(|name| (index, (*name).to_owned())));
        let tsconfigs = tsconfigs.get(index).map_or_default(Vec::as_slice);
        for reference in tsconfig_refs(&ws.dir, tsconfigs) {
            config_texts.push((index, reference));
        }
        if index == 0 && !production {
            for script in workflow_scripts(root) {
                ws_scripts.push((index, script, false));
            }
            for script in hook_scripts(root) {
                ws_scripts.push((index, script, false));
            }
        }
        Inputs {
            entries,
            string_files,
            config_texts,
            config_patterns,
            ws_scripts,
            project,
        }
    };
    let found: Vec<Inputs> = workspaces
        .par_iter()
        .enumerate()
        .zip(&layouts)
        .map(inputs)
        .collect();
    for inputs in found {
        entries.extend(inputs.entries);
        string_files.extend(inputs.string_files);
        config_texts.extend(inputs.config_texts);
        config_patterns.extend(inputs.config_patterns);
        ws_scripts.extend(inputs.ws_scripts);
        project_sets.push(inputs.project);
    }
    let mut parsed_scripts: Vec<(usize, scripts::Parsed, bool)> = Vec::new();
    let mut read_builds: HashSet<(usize, PathBuf, bool)> = HashSet::new();
    for (index, script, report) in ws_scripts {
        let parsed = scripts::parse(&script);
        if let Some(ws) = workspaces.get(index) {
            if script.contains("vitest") && script.contains("--coverage") {
                let providers = coverage::providers(&ws.dir, &script);
                config_texts.extend(providers.into_iter().map(|name| (index, name)));
            }
            for file in &parsed.files {
                if let Some((_, installed)) = file.rsplit_once("node_modules/") {
                    config_texts.extend(package_name(installed).map(|name| (index, name)));
                    continue;
                }
                for path in source_candidates(&ws.dir, file)
                    .into_iter()
                    .chain(source_candidates(root, file))
                    .chain(compiled_script(&workspaces, &layouts, &ws.dir, file))
                {
                    if is_script(&path) {
                        let is_config = parsed.build_configs.contains(file);
                        if read_builds.insert((index, path.clone(), is_config)) {
                            entries.extend(if is_config {
                                builds::named_by_config(&path, &ws.dir)
                            } else {
                                builds::named_by_script(&path, &ws.dir)
                            });
                        }
                        _ = entries.insert(path);
                        break;
                    }
                }
            }
            for patterns in &parsed.commands {
                let patterns = patterns.iter().map(|pattern| {
                    let (sign, body) = scripts::signed(pattern);
                    let path = absolute(&ws.dir, body);
                    format!("{sign}{}", rel_path(root, Path::new(&path)))
                });
                config_patterns.push(Patterns::new(&patterns.collect::<Vec<_>>()));
            }
            for (_, file) in &parsed.configs {
                let path = PathBuf::from(absolute(&ws.dir, file));
                if path.file_name().is_some_and(|name| name == "package.json") {
                    continue;
                }
                if is_script(&path) && path.is_file() {
                    _ = string_files.insert(path.clone());
                    _ = entries.insert(path);
                } else if path.is_file()
                    && let Some(text) = crate::skipped::text_in_any_encoding(&path)
                {
                    config_texts.push((index, text));
                }
            }
        }
        parsed_scripts.push((index, parsed, report));
    }
    config_patterns.retain(|patterns| !patterns.is_empty());
    entries.extend(
        owned
            .iter()
            .flatten()
            .map(|(path, _)| path)
            .filter(|path| {
                let rel = rel_path(root, path);
                config_patterns
                    .iter()
                    .any(|patterns| patterns.matches(&rel))
            })
            .cloned(),
    );

    let primary = resolver(true);
    let fallback = resolver(false);
    let mut paths: Vec<alias::Mapping> = workspaces
        .iter()
        .flat_map(|ws| {
            ws.scope
                .paths
                .iter()
                .map(|(key, targets)| alias::Mapping::new(&ws.dir, key, targets))
        })
        .collect();
    alias::sort(&mut paths);
    let mut mappings: Vec<alias::Mapping> = workspaces
        .iter()
        .flat_map(|ws| {
            ws.plugins
                .iter()
                .flat_map(|plugin| &plugin.alias)
                .map(|(key, targets)| alias::Mapping::new(&ws.dir, key, targets))
        })
        .collect();
    mappings.extend(workspaces.iter().flat_map(config_aliases));
    alias::sort(&mut mappings);
    let workspace_names: HashMap<String, usize> = workspaces
        .iter()
        .enumerate()
        .map(|(i, w)| (w.name.clone(), i))
        .collect();
    let scopes = paths.iter().chain(&mappings).map(|m| m.scope.clone());
    let mut graph = Graph {
        gitignores: Mutex::default(),
        bare: bare::Bare::new(scopes),
        elsewhere: Mutex::default(),
        root: root.to_path_buf(),
        resolvers: [&primary, &fallback],
        paths,
        mappings,
        nodes: Vec::new(),
        index: HashMap::new(),
        folders,
        workspace_names,
        workspace_paths: workspaces.iter().map(|w| w.dir.clone()).collect(),
        fronts: workspaces.iter().map(|_| OnceLock::new()).collect(),
        string_files,
        layouts,
        twins: condition_twins(&workspaces),
        tells: true,
    };
    graph.build(&entries);
    let ambient: BTreeSet<PathBuf> = project_sets
        .iter()
        .flatten()
        .filter(|path| is_declaration(path) && !graph.index.contains_key(*path))
        .filter(|path| declares_globals(path))
        .cloned()
        .collect();
    graph.tells = false;
    graph.build(&ambient);
    entries.extend(ambient.iter().cloned());
    let names = workspaces.iter().filter(|ws| !ws.name.is_empty());
    let names: Vec<String> = names
        .flat_map(|ws| [format!("'{}/", ws.name), format!("\"{}/", ws.name)])
        .collect();
    graph.build(&reaching_out(apart, &separate, &names));

    let entry_index: HashSet<usize> = entries
        .iter()
        .filter_map(|p| graph.index.get(p).copied())
        .collect();
    let mut marker = Marker {
        nodes: &graph.nodes,
        used: vec![Used::default(); graph.nodes.len()],
        seen: HashSet::new(),
        seen_all: HashSet::new(),
    };
    for (index, node) in graph.nodes.iter().enumerate() {
        let ws_include = node
            .ws
            .and_then(|w| workspaces.get(w))
            .and_then(|w| w.scope.include_entry_exports)
            .unwrap_or(options.include_entry_exports);
        if entry_index.contains(&index) && !ws_include {
            marker.mark_all(index, false);
        }
        for (import, target) in node.module.imports.iter().zip(&node.import_targets) {
            let Target::File(to) = target else {
                continue;
            };
            if import.all {
                marker.mark_all(*to, import.namespace.is_some());
            }
            for binding in &import.names {
                marker.mark(
                    *to,
                    &binding.name,
                    binding.members.as_ref(),
                    import.namespace.as_deref(),
                );
            }
        }
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            if let (Target::File(to), true) = (target, entry_index.contains(&index) && !ws_include)
            {
                match &reexport.kind {
                    ReExportKind::Named { imported, .. } => {
                        marker.mark(*to, &imported.clone(), None, None);
                    }
                    _ => marker.mark_all(*to, false),
                }
            }
        }
    }
    let used = marker.used;

    let mut issues: Vec<Issue> = Vec::new();
    let manifests = workspaces.iter().map(|w| w.dir.join("package.json"));
    let mut plan = fix::Plan {
        checked: project_sets
            .iter()
            .flatten()
            .cloned()
            .chain(manifests)
            .collect(),
        ..fix::Plan::default()
    };
    let ws_of = |node: &Node| node.ws.and_then(|w| workspaces.get(w));
    let ignored = |node: &Node| {
        root_ignore.matches(&node.rel)
            || is_separate(&node.path, &separate, &owned_dirs)
            || ws_of(node).is_some_and(|w| w.ignore.matches(&rel_path(&w.dir, &node.path)))
    };

    let root_ignore_files = Patterns::new(&config.root.ignore_files);
    let reachable: HashSet<&PathBuf> = graph.nodes.iter().map(|n| &n.path).collect();
    let elsewhere = std::mem::take(
        &mut *graph
            .elsewhere
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    let targets: LazyCell<HashSet<PathBuf>, _> = LazyCell::new(|| {
        reachable
            .par_iter()
            .copied()
            .chain(&elsewhere)
            .filter_map(|path| dunce::canonicalize(path).ok())
            .collect()
    });
    for (index, set) in project_sets.iter().enumerate() {
        let Some(ws) = workspaces.get(index) else {
            continue;
        };
        let ignore_files = Patterns::new(&ws.scope.ignore_files);
        for path in set {
            if reachable.contains(path) {
                continue;
            }
            let rel = rel_path(root, path);
            let ws_rel = rel_path(&ws.dir, path);
            if root_ignore.matches(&rel)
                || ws.ignore.matches(&ws_rel)
                || root_ignore_files.matches(&rel)
                || ignore_files.matches(&ws_rel)
            {
                continue;
            }
            if php.get(index) == Some(&true)
                && (ws_rel.starts_with("public/")
                    || ws_rel.starts_with("vendor/")
                    || !is_module(path))
            {
                continue;
            }
            if dunce::canonicalize(path).is_ok_and(|path| targets.contains(&path)) {
                continue;
            }
            let seen = if options.remove_files {
                Seen::at(path)
            } else {
                Seen::Unread
            };
            plan.files.push((path.clone(), seen));
            issues.push(Issue {
                kind: Kind::Files,
                file: rel.clone(),
                name: rel,
                namespace: None,
                symbol: None,
                at: None,
                group: Vec::new(),
                warn: false,
            });
        }
    }

    let no_unused_names: HashSet<&Path> = workspaces
        .iter()
        .zip(&tsconfigs)
        .filter(|(_, configs)| {
            options.fix
                && configs
                    .iter()
                    .any(|path| tsconfig::forbids_unused_names(path))
        })
        .map(|(ws, _)| ws.dir.as_path())
        .collect();
    for (index, node) in graph.nodes.iter().enumerate() {
        let Some(ws) = ws_of(node) else {
            continue;
        };
        if ignored(node) {
            continue;
        }
        let used = used.get(index).cloned().unwrap_or_default();
        let at = |pos: u32| {
            let (line, col) = node.module.line_col(pos);
            Some(Position {
                line,
                col,
                pos: pos as usize,
            })
        };
        let kind_in_file = |kind: ExportKind| {
            ws.scope
                .ignore_exports_used_in_file
                .as_ref()
                .is_some_and(|counts| counts.counts(kind.label()))
        };
        let in_file = |export: &parse::Export| {
            kind_in_file(match export.kind {
                ExportKind::Variable if export.name != "default" => ExportKind::Unknown,
                kind => kind,
            })
        };
        let is_entry = entry_index.contains(&index)
            && !ws
                .scope
                .include_entry_exports
                .unwrap_or(options.include_entry_exports);
        if !is_entry && !used.all {
            for export in &node.module.exports {
                let usage = used.names.get(&export.name);
                if export.public {
                    continue;
                }
                if let Some(usage) = usage {
                    if export.kind == ExportKind::Enum {
                        let members = usage.as_ref();
                        let local = export
                            .local
                            .as_deref()
                            .and_then(|l| node.module.local.get(l));
                        if local.is_some_and(|u| u.whole) {
                            continue;
                        }
                        for member in &export.members {
                            let used_member = members.is_none_or(|m| m.contains(&member.name))
                                || local.is_some_and(|u| u.members.contains(&member.name))
                                || matches_name(&ws.scope.ignore_members, &member.name);
                            if !used_member {
                                issues.push(Issue {
                                    kind: Kind::EnumMembers,
                                    file: node.rel.clone(),
                                    name: member.name.clone(),
                                    namespace: Some(export.name.clone()),
                                    symbol: None,
                                    at: at(member.pos),
                                    group: Vec::new(),
                                    warn: false,
                                });
                            }
                        }
                    }
                    continue;
                }
                if (in_file(export) || export.kind.is_type())
                    && export
                        .local
                        .as_deref()
                        .and_then(|l| node.module.local.get(l))
                        .is_some_and(|u| u.whole || u.typed || !u.members.is_empty())
                {
                    continue;
                }
                if export
                    .local
                    .as_deref()
                    .and_then(|l| node.module.local.get(l))
                    .is_some_and(|u| u.typed || u.queried && export.kind != ExportKind::Variable)
                {
                    continue;
                }
                let is_type = export.kind.is_type() || export.kind == ExportKind::Enum;
                let (kind, namespace) = if used.namespace_all {
                    (
                        if is_type {
                            Kind::NsTypes
                        } else {
                            Kind::NsExports
                        },
                        None,
                    )
                } else if is_type {
                    (Kind::Types, used.namespaces.iter().next().cloned())
                } else {
                    (Kind::Exports, used.namespaces.iter().next().cloned())
                };
                let is_left_unused = is_typescript(&node.path)
                    && no_unused_names.contains(ws.dir.as_path())
                    && export
                        .local
                        .as_deref()
                        .is_some_and(|local| !node.module.local.contains_key(local));
                if !export.fix.is_empty() && !is_left_unused {
                    plan.exports.push(fix::Removal {
                        path: node.path.clone(),
                        file: node.rel.clone(),
                        name: export.name.clone(),
                        digest: node.module.digest,
                        kind,
                        ranges: export.fix.clone(),
                        list: export.list,
                    });
                }
                issues.push(Issue {
                    kind,
                    file: node.rel.clone(),
                    name: export.name.clone(),
                    namespace,
                    symbol: match export.kind {
                        ExportKind::Unknown => None,
                        ExportKind::Variable if export.name != "default" => None,
                        other => Some(other.label()),
                    },
                    at: at(export.pos),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
        if !is_entry && !used.all {
            for reexport in &node.module.reexports {
                let exported = match &reexport.kind {
                    ReExportKind::Named { exported, .. } | ReExportKind::Namespace { exported } => {
                        exported
                    }
                    ReExportKind::Star => continue,
                };
                if used.names.contains_key(exported) {
                    continue;
                }
                let typed = reexport.typed || is_type_export(&graph.nodes, index, exported, 0);
                let here = node.module.local.get(exported);
                let counts = ws.scope.ignore_exports_used_in_file.as_ref();
                let in_file =
                    counts.is_some_and(|counts| counts.counts(ExportKind::Unknown.label()));
                if here.is_some_and(|u| u.typed || u.queried || (in_file || typed) && u.whole) {
                    continue;
                }
                let kind = match (used.namespace_all, typed) {
                    (true, true) => Kind::NsTypes,
                    (true, false) => Kind::NsExports,
                    (false, true) => Kind::Types,
                    (false, false) => Kind::Exports,
                };
                issues.push(Issue {
                    kind,
                    file: node.rel.clone(),
                    name: exported.clone(),
                    namespace: if used.namespace_all {
                        None
                    } else {
                        used.namespaces.iter().next().cloned()
                    },
                    symbol: None,
                    at: at(reexport.at),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
        let mut by_local: BTreeMap<&str, Vec<&parse::Export>> = BTreeMap::new();
        for export in &node.module.exports {
            if export.list.is_some() {
                continue;
            }
            if let Some(local) = export.local.as_deref() {
                by_local.entry(local).or_default().push(export);
            }
        }
        for (_, group) in by_local {
            if group.len() > 1 {
                let mut group = group;
                group.sort_by_key(|e| e.pos);
                issues.push(Issue {
                    kind: Kind::Duplicates,
                    file: node.rel.clone(),
                    name: group
                        .iter()
                        .map(|e| e.name.as_str())
                        .collect::<Vec<_>>()
                        .join("|"),
                    namespace: None,
                    symbol: None,
                    at: None,
                    group: group.iter().map(|e| (e.name.clone(), at(e.pos))).collect(),
                    warn: false,
                });
            }
        }
        let mut seen_unresolved = HashSet::new();
        for (import, target) in node.module.imports.iter().zip(&node.import_targets) {
            if matches!(target, Target::Unresolved)
                && !is_a_folder_above(&import.specifier)
                && !ambient.contains(&node.path)
                && !matches_name(&ws.scope.ignore_unresolved, &import.specifier)
                && seen_unresolved.insert(import.specifier.as_str())
            {
                issues.push(Issue {
                    kind: Kind::Unresolved,
                    file: node.rel.clone(),
                    name: import.specifier.clone(),
                    namespace: None,
                    symbol: None,
                    at: at(import.pos),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
        for (reexport, target) in node.module.reexports.iter().zip(&node.reexport_targets) {
            if matches!(target, Target::Unresolved)
                && !is_a_folder_above(&reexport.specifier)
                && !matches_name(&ws.scope.ignore_unresolved, &reexport.specifier)
                && seen_unresolved.insert(reexport.specifier.as_str())
            {
                issues.push(Issue {
                    kind: Kind::Unresolved,
                    file: node.rel.clone(),
                    name: reexport.specifier.clone(),
                    namespace: None,
                    symbol: None,
                    at: at(reexport.pos),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
    }

    let names: BTreeSet<String> = workspaces.iter().map(|w| w.name.clone()).collect();
    let mut unlisted: Vec<(usize, Issue)> = Vec::new();
    let mocked: HashSet<&str> = graph
        .nodes
        .iter()
        .filter(|node| {
            let folder = node.path.parent().and_then(Path::file_name);
            folder.is_some_and(|folder| folder == "__mocks__")
        })
        .filter_map(|node| node.path.file_stem()?.to_str())
        .collect();
    let mut unlisted_binaries: Vec<(usize, String)> = Vec::new();
    {
        let workspaces_scripts: Vec<BTreeSet<String>> = workspaces
            .iter()
            .map(|w| {
                w.manifest
                    .get("scripts")
                    .and_then(Json::as_object)
                    .map_or_default(|o| o.keys().cloned().collect())
            })
            .collect();
        let mut deputy = Deputy {
            workspaces: &mut workspaces,
            names,
            strict: options.strict,
        };
        for (ws, packages) in used_by_files.iter().enumerate() {
            for package in packages {
                deputy.soft(ws, package);
            }
        }
        for node in &graph.nodes {
            let Some(ws) = node.ws else {
                continue;
            };
            if is_separate(&node.path, &separate, &owned_dirs) {
                for target in node.import_targets.iter().chain(&node.reexport_targets) {
                    if let Target::External { package, .. } = target {
                        deputy.soft(ws, package);
                    }
                }
                continue;
            }
            let declares = is_declaration(&node.path);
            let externals = node
                .module
                .imports
                .iter()
                .map(|i| (i.specifier.as_str(), i.pos, i.type_only))
                .zip(&node.import_targets)
                .chain(
                    node.module
                        .reexports
                        .iter()
                        .map(|r| (r.specifier.as_str(), r.pos, false))
                        .zip(&node.reexport_targets),
                );
            for ((specifier, pos, type_only), target) in externals {
                let type_only = type_only || declares;
                let internal = match target {
                    Target::External { .. } => None,
                    _ => package_name(specifier)
                        .filter(|name| deputy.names.contains(name) || deputy.listed(ws, name)),
                };
                let missing = match (target, &internal) {
                    (Target::External { package, resolved }, _) => (!deputy
                        .external(ws, package, specifier, type_only, *resolved))
                    .then(|| package.clone()),
                    (_, Some(name)) => (!deputy.external(ws, name, specifier, type_only, true))
                        .then(|| name.clone()),
                    _ => None,
                };
                if let Some(package) = missing.filter(|name| !mocked.contains(name.as_str())) {
                    let (line, col) = node.module.line_col(pos);
                    unlisted.push((
                        ws,
                        Issue {
                            kind: Kind::Unlisted,
                            file: node.rel.clone(),
                            name: package,
                            namespace: None,
                            symbol: None,
                            at: Some(Position {
                                line,
                                col,
                                pos: pos as usize,
                            }),
                            group: Vec::new(),
                            warn: false,
                        },
                    ));
                }
            }
            for name in node.module.augmented.iter().filter_map(|n| package_name(n)) {
                deputy.soft(ws, &name);
            }
            for command in &node.module.commands {
                let parsed = scripts::parse(command);
                for name in parsed.packages.iter().chain(&parsed.optional_binaries) {
                    deputy.soft(ws, name);
                }
                let tools = parsed.tools.iter().chain(&parsed.optional_binaries);
                for name in tools.chain(&parsed.binaries) {
                    _ = deputy.binary(ws, name);
                    deputy.soft(ws, name);
                }
            }
            if graph.string_files.contains(&node.path) {
                for value in &node.module.strings {
                    for candidate in candidates(value) {
                        deputy.soft(ws, &candidate);
                    }
                }
            }
        }
        let mut judged: HashSet<(usize, String)> = HashSet::new();
        for (ws, text) in &config_texts {
            for token in tokens(text) {
                let word = (*ws, token);
                if judged.contains(&word) {
                    continue;
                }
                for candidate in candidates(&word.1) {
                    deputy.soft(*ws, &candidate);
                }
                _ = judged.insert(word);
            }
        }
        for (ws, parsed, report) in &parsed_scripts {
            if !report {
                let names = parsed.optional_binaries.iter().chain(&parsed.tools);
                for name in names.chain(&parsed.binaries).chain(&parsed.packages) {
                    deputy.anywhere(name);
                }
            }
            for package in &parsed.packages {
                deputy.soft(*ws, package);
            }
            let names = workspaces_scripts.get(*ws);
            for binary in &parsed.optional_binaries {
                if !deputy.binary(*ws, binary) {
                    deputy.hold(*ws, binary);
                }
                deputy.soft(*ws, binary);
            }
            for tool in &parsed.tools {
                if names.is_some_and(|names| names.contains(tool)) {
                    continue;
                }
                if !deputy.binary(*ws, tool) {
                    deputy.hold(*ws, tool);
                }
                deputy.soft(*ws, tool);
            }
            for binary in &parsed.binaries {
                if deputy.binary(*ws, binary) {
                    continue;
                }
                deputy.hold(*ws, binary);
                if !report || names.is_some_and(|names| names.contains(binary)) {
                    continue;
                }
                unlisted_binaries.push((*ws, binary.clone()));
            }
        }
    }
    unlisted.sort_by_key(|(_, issue)| issue.at.as_ref().map(|at| at.pos));
    let mut seen_unlisted = HashSet::new();
    for (ws, issue) in unlisted {
        let Some(w) = workspaces.get(ws) else {
            continue;
        };
        if !seen_unlisted.insert((issue.file.clone(), issue.name.clone())) {
            continue;
        }
        let inside = rel_path(&w.dir, &root.join(&issue.file));
        if matches_name(&w.scope.ignore_dependencies, &issue.name)
            || root_ignore.matches(&issue.file)
            || w.ignore.matches(&inside)
        {
            continue;
        }
        issues.push(issue);
    }
    let mut seen_binaries = BTreeSet::new();
    for (ws, binary) in unlisted_binaries {
        let Some(w) = workspaces.get(ws) else {
            continue;
        };
        if plugins::GLOBAL_BINARIES.contains(&binary)
            || matches_name(&w.scope.ignore_binaries, &binary)
            || !seen_binaries.insert((ws, binary.clone()))
        {
            continue;
        }
        issues.push(Issue {
            kind: Kind::Binaries,
            file: rel_path(root, &w.dir.join("package.json")),
            name: binary,
            namespace: None,
            symbol: None,
            at: None,
            group: Vec::new(),
            warn: false,
        });
    }
    for ws in &workspaces {
        let manifest = rel_path(root, &ws.dir.join("package.json"));
        let mut production_deps: Vec<&String> = ws.deps.iter().collect();
        if options.strict {
            production_deps.extend(ws.peer.iter().filter(|p| !ws.optional_peer.contains(*p)));
        }
        for dep in production_deps {
            if is_referenced(ws, dep, &mut BTreeSet::new())
                || ws.optional.contains(dep)
                || IGNORED_DEPENDENCIES.contains(&dep.as_str())
                || matches_name(&ws.scope.ignore_dependencies, dep)
            {
                continue;
            }
            if ws.keeps(dep) {
                plan.kept
                    .push((ws.dir.join("package.json"), "dependencies"));
            } else {
                plan.dependencies.push((
                    ws.dir.join("package.json"),
                    "dependencies".to_owned(),
                    dep.clone(),
                ));
            }
            issues.push(Issue {
                kind: Kind::Dependencies,
                file: manifest.clone(),
                name: dep.clone(),
                namespace: None,
                symbol: None,
                at: package_location(&ws.manifest_text, "dependencies", dep),
                group: Vec::new(),
                warn: false,
            });
        }
        if !production {
            for dep in &ws.dev {
                let in_deps = ws.deps.contains(dep);
                if !in_deps && is_referenced(ws, dep, &mut BTreeSet::new()) {
                    continue;
                }
                if (IGNORED_DEPENDENCIES.contains(&dep.as_str()) && !in_deps)
                    || matches_name(&ws.scope.ignore_dependencies, dep)
                {
                    continue;
                }
                if ws.keeps(dep) {
                    plan.kept
                        .push((ws.dir.join("package.json"), "devDependencies"));
                } else {
                    plan.dependencies.push((
                        ws.dir.join("package.json"),
                        "devDependencies".to_owned(),
                        dep.clone(),
                    ));
                }
                issues.push(Issue {
                    kind: Kind::DevDependencies,
                    file: manifest.clone(),
                    name: dep.clone(),
                    namespace: None,
                    symbol: None,
                    at: package_location(&ws.manifest_text, "devDependencies", dep),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
        for dep in &ws.optional_peer {
            if ws.referenced.contains(dep) && !ws.deps.contains(dep) && !ws.dev.contains(dep) {
                issues.push(Issue {
                    kind: Kind::OptionalPeerDependencies,
                    file: manifest.clone(),
                    name: dep.clone(),
                    namespace: None,
                    symbol: None,
                    at: package_location(&ws.manifest_text, "peerDependencies", dep),
                    group: Vec::new(),
                    warn: false,
                });
            }
        }
    }

    if options.fix {
        let read = graph.nodes.len();
        let gone: HashSet<&PathBuf> = plan.files.iter().map(|(path, _)| path).collect();
        let others = owned.iter().flatten().map(|(path, _)| path);
        let others = others.filter(|path| !options.remove_files || !gone.contains(path));
        graph.build(&others.cloned().collect());
        let kept = kept_exports(&graph, read);
        plan.exports
            .retain(|removal| !kept.contains(&(removal.path.clone(), removal.name.clone())));
    }
    let enabled = enabled_kinds(&config, options);
    if enabled.contains(&Kind::Cycles) {
        issues.extend(cycles(&graph));
    }
    let workspace_filter = options.workspace.as_ref().and_then(|w| {
        let folder = match w.trim_start_matches("./").trim_end_matches('/') {
            "" if !w.is_empty() => ".",
            folder => folder,
        };
        workspaces
            .iter()
            .find(|ws| ws.name == *w || ws.rel == folder)
            .map(|ws| rel_path(root, &ws.dir))
    });
    let has_workspace = options.workspace.is_none() || workspace_filter.is_some();
    let ignore_issues: Vec<(Patterns, Vec<String>)> = config
        .ignore_issues
        .iter()
        .map(|(p, t)| (Patterns::new(std::slice::from_ref(p)), t.clone()))
        .collect();
    let generated: HashSet<String> = issues
        .iter()
        .map(|issue| issue.file.as_str())
        .collect::<HashSet<_>>()
        .into_iter()
        .filter(|file| !file.ends_with("package.json") && graph.is_gitignored(&root.join(file)))
        .map(str::to_owned)
        .collect();
    issues.retain(|issue| {
        has_workspace
            && enabled.contains(&issue.kind)
            && !generated.contains(&issue.file)
            && workspace_filter
                .as_ref()
                .is_none_or(|w| w.is_empty() || issue.file.starts_with(&format!("{w}/")))
            && !ignore_issues.iter().any(|(p, types)| {
                p.matches(&issue.file)
                    && (types.is_empty() || types.iter().any(|t| t == issue.kind.key()))
            })
    });
    for issue in &mut issues {
        issue.warn = config
            .rules
            .get(issue.kind.key())
            .is_some_and(|l| l == "warn")
            || (issue.kind == Kind::Cycles && !config.rules.contains_key("cycles"));
    }
    plan.retain(root, &issues);
    Ok(Analysis {
        issues,
        fixes: plan,
        files: graph.nodes.len(),
        workspaces: workspaces.len(),
        has_workspace,
        names: workspaces.iter().map(Ws::shown).collect(),
        unread: config.unread,
        looked_at,
        manifests: all_manifests,
        lost: config.lost,
    })
}

fn enabled_kinds(config: &KnipConfig, options: &Options) -> BTreeSet<Kind> {
    let mut include: Vec<String> = config.include.clone();
    include.extend(options.include.iter().cloned());
    let mut exclude: Vec<String> = config.exclude.clone();
    exclude.extend(options.exclude.iter().cloned());
    if options.only_dependencies {
        include.extend(
            [
                "dependencies",
                "devDependencies",
                "optionalPeerDependencies",
                "unlisted",
                "binaries",
                "unresolved",
            ]
            .map(str::to_owned),
        );
    }
    if options.only_exports {
        include.extend(
            [
                "exports",
                "nsExports",
                "types",
                "nsTypes",
                "enumMembers",
                "namespaceMembers",
                "duplicates",
            ]
            .map(str::to_owned),
        );
    }
    if options.only_files {
        include.push("files".to_owned());
    }
    let mut set: BTreeSet<Kind> = if include.is_empty() {
        Kind::ALL.into_iter().filter(|k| k.default_on()).collect()
    } else {
        let mut set: BTreeSet<Kind> = include.iter().filter_map(|k| Kind::from_key(k)).collect();
        if include.iter().any(|k| k == "nsExports" || k == "nsTypes") && !options.only_exports {
            set.extend(Kind::ALL.into_iter().filter(|k| k.default_on()));
        }
        set
    };
    for key in &exclude {
        if let Some(kind) = Kind::from_key(key) {
            _ = set.remove(&kind);
        }
    }
    for (key, level) in &config.rules {
        if level == "off"
            && let Some(kind) = Kind::from_key(key)
        {
            _ = set.remove(&kind);
        }
    }
    if options.production {
        _ = set.remove(&Kind::DevDependencies);
    }
    set
}

fn cycles(graph: &Graph<'_>) -> Vec<Issue> {
    let count = graph.nodes.len();
    let edges: Vec<Vec<usize>> = graph
        .nodes
        .iter()
        .map(|n| {
            let mut out: Vec<usize> = n
                .module
                .imports
                .iter()
                .zip(&n.import_targets)
                .filter(|(i, _)| !i.type_only)
                .filter_map(|(_, t)| match t {
                    Target::File(to) => Some(*to),
                    _ => None,
                })
                .chain(n.reexport_targets.iter().filter_map(|t| match t {
                    Target::File(to) => Some(*to),
                    _ => None,
                }))
                .collect();
            out.sort_unstable();
            out.dedup();
            out
        })
        .collect();
    let mut index = vec![usize::MAX; count];
    let mut low = vec![0; count];
    let mut on_stack = vec![false; count];
    let mut stack = Vec::new();
    let mut next = 0;
    let mut components: Vec<Vec<usize>> = Vec::new();
    for start in 0..count {
        if index.get(start) != Some(&usize::MAX) {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(start, 0)];
        while let Some((v, child)) = work.pop() {
            if child == 0 {
                if let Some(slot) = index.get_mut(v) {
                    *slot = next;
                }
                if let Some(slot) = low.get_mut(v) {
                    *slot = next;
                }
                next += 1;
                stack.push(v);
                if let Some(slot) = on_stack.get_mut(v) {
                    *slot = true;
                }
            }
            let neighbours = edges.get(v).map_or_default(Vec::as_slice);
            if let Some(&w) = neighbours.get(child) {
                work.push((v, child + 1));
                if index.get(w) == Some(&usize::MAX) {
                    work.push((w, 0));
                } else if on_stack.get(w) == Some(&true) {
                    let wi = index.get(w).copied().unwrap_or(0);
                    if let Some(slot) = low.get_mut(v) {
                        *slot = (*slot).min(wi);
                    }
                }
                continue;
            }
            if let Some((parent, _)) = work.last() {
                let lv = low.get(v).copied().unwrap_or(0);
                if let Some(slot) = low.get_mut(*parent) {
                    *slot = (*slot).min(lv);
                }
            }
            if low.get(v) == index.get(v) {
                let mut component = Vec::new();
                while let Some(w) = stack.pop() {
                    if let Some(slot) = on_stack.get_mut(w) {
                        *slot = false;
                    }
                    component.push(w);
                    if w == v {
                        break;
                    }
                }
                if component.len() > 1 {
                    components.push(component);
                }
            }
        }
    }
    components
        .into_iter()
        .filter_map(|mut component| {
            component.sort_by_key(|i| graph.nodes.get(*i).map(|n| n.rel.clone()));
            let first = graph.nodes.get(*component.first()?)?;
            Some(Issue {
                kind: Kind::Cycles,
                file: first.rel.clone(),
                name: first.rel.clone(),
                namespace: None,
                symbol: None,
                at: None,
                group: component
                    .iter()
                    .filter_map(|i| graph.nodes.get(*i))
                    .map(|n| (n.rel.clone(), None))
                    .collect(),
                warn: true,
            })
        })
        .collect()
}

fn resolver(types: bool) -> Resolver {
    let mut conditions: Vec<String> = Vec::new();
    if types {
        conditions.push("types".to_owned());
    }
    conditions.extend(
        [
            "development",
            "import",
            "require",
            "node",
            "module",
            "browser",
            "default",
        ]
        .map(str::to_owned),
    );
    Resolver::new(ResolveOptions {
        extensions: [
            ".ts", ".tsx", ".d.ts", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json", ".vue",
            ".svelte", ".astro", ".mdx", ".gts", ".gjs", ".node",
        ]
        .map(str::to_owned)
        .to_vec(),
        extension_alias: vec![
            (
                ".js".into(),
                vec![
                    ".ts".into(),
                    ".tsx".into(),
                    ".d.ts".into(),
                    ".js".into(),
                    ".jsx".into(),
                ],
            ),
            (".jsx".into(), vec![".tsx".into(), ".jsx".into()]),
            (".mjs".into(), vec![".mts".into(), ".mjs".into()]),
            (".cjs".into(), vec![".cts".into(), ".cjs".into()]),
        ],
        main_fields: if types {
            vec![
                "types".into(),
                "typings".into(),
                "module".into(),
                "main".into(),
            ]
        } else {
            vec!["module".into(), "main".into()]
        },
        condition_names: conditions,
        tsconfig: Some(TsconfigDiscovery::Auto),
        builtin_modules: true,
        ..ResolveOptions::default()
    })
}

fn project_apart(root: &Path, start: &Path, config: Option<&Path>) -> Option<PathBuf> {
    let mut members = None;
    for folder in start.ancestors().take_while(|folder| *folder != root) {
        let manifest = folder.join("package.json");
        if !rasp_write::is_there(&manifest) {
            continue;
        }
        if members.is_none() {
            let config = config::load(root, config).ok()?;
            members = Some(member_manifests(root, &config));
        }
        if members.as_ref()?.contains(&manifest) {
            return None;
        }
        if is_own_project(&manifest) {
            return Some(folder.to_path_buf());
        }
    }
    None
}

pub(crate) fn root_of(start: &Path, config: Option<&Path>) -> Result<PathBuf> {
    let mut dir = Some(start);
    let mut found = None;
    while let Some(current) = dir {
        if rasp_write::is_there(&current.join("package.json")) {
            found = Some(current.to_path_buf());
        }
        if current.join(".git").exists() {
            break;
        }
        dir = current.parent();
    }
    if let Ok(ws) = crate::workspaces::Workspace::load(start)
        && rasp_write::is_there(&ws.root.join("package.json"))
    {
        return Ok(project_apart(&ws.root, start, config).unwrap_or(ws.root));
    }
    let mut dir = Some(start);
    while let Some(current) = dir {
        if rasp_write::is_there(&current.join("package.json")) {
            return Ok(current.to_path_buf());
        }
        dir = current.parent();
    }
    found.context("no package.json found")
}

pub(crate) fn plugin_names() -> Vec<&'static str> {
    plugins::names()
}

pub(crate) fn plugin_count() -> usize {
    plugins::count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_belongs_to_the_deepest_package_around_it() {
        let folders = Folders {
            workspaces: Dirs(
                ["/p", "/p/a", "/p/a/b", "/p/ab"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, dir)| (PathBuf::from(dir), index))
                    .collect(),
            ),
            ..Folders::default()
        };
        for (file, owner) in [
            ("/p/x.ts", Some(0)),
            ("/p/a/x.ts", Some(1)),
            ("/p/a/src/lib/x.ts", Some(1)),
            ("/p/a/src/lib/y.ts", Some(1)),
            ("/p/a/b/x.ts", Some(2)),
            ("/p/a/bc/x.ts", Some(1)),
            ("/p/ab/x.ts", Some(3)),
            ("/q/x.ts", None),
        ] {
            assert_eq!(folders.owner(Path::new(file)), owner, "{file}");
        }
        let known = folders.known.into_inner().unwrap_or_default();
        assert_eq!(known.len(), 7, "one look for each folder: {known:?}");
    }

    #[test]
    fn a_file_is_found_under_each_of_its_endings() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        std::fs::create_dir_all(dir.join("lib/deep")).unwrap();
        for name in ["one.mts", "lib/two.jsx", "lib/deep/index.js"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        for (entry, file) in [
            ("./one", "one.mts"),
            ("./dist/../one.js", "one.mts"),
            ("lib/two.js", "lib/two.jsx"),
            ("./lib/deep", "lib/deep/index.js"),
            ("lib/deep/index.js", "lib/deep/index.js"),
        ] {
            let found = source_candidates(dir, entry);
            assert_eq!(found, [dir.join(file)], "{entry}");
        }
        for entry in ["three", "lib", ".", "", "one/"] {
            assert!(source_candidates(dir, entry).is_empty(), "{entry}");
        }
    }

    #[test]
    fn a_file_belongs_to_the_deepest_workspace_above_it() {
        let workspaces: Vec<Ws> = ["/r", "/r/packages/a", "/r/packages/a/b", "/r/packages/ab"]
            .into_iter()
            .map(|dir| Ws {
                dir: PathBuf::from(dir),
                ..Ws::default()
            })
            .collect();
        let dirs = Dirs::of(&workspaces);
        for (path, owner) in [
            ("/r/x.ts", Some(0)),
            ("/r/packages/x.ts", Some(0)),
            ("/r/packages/a/x.ts", Some(1)),
            ("/r/packages/a/b/c/x.ts", Some(2)),
            ("/r/packages/ab/x.ts", Some(3)),
            ("/other/x.ts", None),
        ] {
            assert_eq!(dirs.owner(Path::new(path)), owner, "{path}");
        }
        let above: Vec<usize> = dirs.above(Path::new("/r/packages/a/b")).collect();
        assert_eq!(above, [2, 1, 0], "the nearest first");
    }
}
