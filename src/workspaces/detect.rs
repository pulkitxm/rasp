use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Pnpm,
    Npm,
    Yarn,
    Bun,
    Cargo,
    Go,
    Uv,
    Nx,
}

impl Kind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Npm => "npm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
            Self::Cargo => "cargo",
            Self::Go => "go",
            Self::Uv => "uv",
            Self::Nx => "nx",
        }
    }

    pub(crate) const fn is_js(self) -> bool {
        matches!(
            self,
            Self::Pnpm | Self::Npm | Self::Yarn | Self::Bun | Self::Nx
        )
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Member {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) deps: Vec<String>,
}

impl Member {
    fn folders(&self) -> impl Iterator<Item = &str> {
        self.deps.iter().filter_map(|dep| dep.strip_prefix(FOLDER))
    }
}

pub(crate) const FOLDER: &str = "./";

#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) kinds: BTreeSet<Kind>,
    pub(crate) tools: BTreeSet<&'static str>,
    pub(crate) members: Vec<Member>,
    pub(crate) outside: Vec<Member>,
    pub(crate) patterns: BTreeMap<Kind, Vec<String>>,
    pub(crate) adds_the_root: bool,
}

pub(crate) fn read(path: &Path) -> Result<Option<String>> {
    match crate::engine::read_text(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn json(path: &Path) -> Result<Option<Json>> {
    read(path)?
        .map(|text| {
            serde_json::from_str(&text).with_context(|| format!("invalid {}", path.display()))
        })
        .transpose()
}

fn toml_file(path: &Path) -> Result<Option<toml::Table>> {
    read(path)?
        .map(|text| {
            text.parse()
                .with_context(|| format!("invalid {}", path.display()))
        })
        .transpose()
}

fn normalize(pattern: &str) -> String {
    let trimmed = pattern
        .trim()
        .trim_start_matches("./")
        .trim_end_matches('/');
    if trimmed.is_empty() {
        ".".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn matcher(patterns: &[String]) -> Result<(GlobSet, GlobSet)> {
    let mut include = GlobSetBuilder::new();
    let mut exclude = GlobSetBuilder::new();
    for pattern in patterns {
        let (negated, body) = pattern
            .strip_prefix('!')
            .map_or((false, pattern.as_str()), |rest| (true, rest));
        let body = normalize(body);
        for body in [Some(body.as_str()), body.strip_suffix("/**")]
            .into_iter()
            .flatten()
        {
            let glob = GlobBuilder::new(body)
                .literal_separator(true)
                .build()
                .with_context(|| format!("bad workspace pattern `{pattern}`"))?;
            if negated {
                _ = exclude.add(glob);
            } else {
                _ = include.add(glob);
            }
        }
    }
    Ok((include.build()?, exclude.build()?))
}

pub(crate) fn matches(patterns: &[String], path: &str) -> bool {
    matcher(patterns).is_ok_and(|(include, exclude)| {
        let path = if path.is_empty() { "." } else { path };
        include.is_match(path) && !exclude.is_match(path)
    })
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn depth(patterns: &[String]) -> Option<usize> {
    let mut max = 0;
    for pattern in patterns {
        if pattern.contains("**") {
            return None;
        }
        max = max.max(
            normalize(pattern.trim_start_matches('!'))
                .split('/')
                .count(),
        );
    }
    Some(max)
}

fn is_below_the_root(path: &str) -> bool {
    Path::new(path)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
}

fn hidden_starts(root: &Path, pattern: &str) -> Vec<String> {
    let pattern = normalize(pattern);
    let fixed: Vec<&str> = pattern
        .split('/')
        .take_while(|part| !part.contains(['*', '?', '[', '{', '!']))
        .collect();
    let is_hidden = fixed
        .iter()
        .any(|part| part.starts_with('.') && *part != "..");
    let Some(next) = pattern.split('/').nth(fixed.len()) else {
        return Vec::new();
    };
    if fixed.contains(&"..") {
        return Vec::new();
    }
    if is_hidden {
        return vec![fixed.join("/")];
    }
    let Some(names) = Glob::new(next).ok().filter(|_| next.starts_with('.')) else {
        return Vec::new();
    };
    let names = names.compile_matcher();
    rasp_write::folder_if_allowed(&root.join(fixed.join("/")))
        .into_iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| names.is_match(name) && name != ".git")
        .map(|name| [&fixed[..], &[name.as_str()]].concat().join("/"))
        .collect()
}

pub(crate) fn expand(root: &Path, patterns: &[String], manifest: &str) -> Result<Vec<String>> {
    let (include, exclude) = matcher(patterns)?;
    let mut found = Vec::new();
    if include.is_match(".") && root.join(manifest).is_file() {
        found.push(String::new());
    }
    let mut walker = rasp_grep::ignore::WalkBuilder::new(root);
    for folder in patterns.iter().flat_map(|p| hidden_starts(root, p)) {
        _ = walker.add(root.join(folder));
    }
    _ = walker
        .hidden(true)
        .parents(true)
        .max_depth(depth(patterns))
        .filter_entry(|entry| {
            entry.file_name() != "node_modules"
                && !(entry.file_name() == "target" && entry.path().join("CACHEDIR.TAG").is_file())
        });
    for entry in crate::skipped::every(&walker)? {
        if !entry.file_type().is_some_and(|t| t.is_dir()) || entry.path() == root {
            continue;
        }
        let rel = relative(root, entry.path());
        if include.is_match(&rel)
            && !exclude.is_match(&rel)
            && entry.path().join(manifest).is_file()
        {
            found.push(rel);
        }
    }
    found.extend(
        patterns
            .iter()
            .filter(|pattern| !pattern.contains(['*', '?', '[', '{', '!']))
            .map(|pattern| normalize(pattern))
            .filter(|path| is_below_the_root(path) && !exclude.is_match(path))
            .filter(|path| root.join(path).join(manifest).is_file()),
    );
    found.sort();
    found.dedup();
    Ok(found)
}

fn strings(value: Option<&Json>) -> Vec<String> {
    value.and_then(Json::as_array).map_or_default(|items| {
        items
            .iter()
            .filter_map(Json::as_str)
            .map(str::to_owned)
            .collect()
    })
}

fn js_member(root: &Path, path: &str, kind: Kind) -> Result<Option<Member>> {
    let Some(manifest) = json(&root.join(path).join("package.json"))? else {
        return Ok(None);
    };
    let name = manifest
        .get("name")
        .and_then(Json::as_str)
        .map_or_else(|| last_segment(path), str::to_owned);
    let mut deps = Vec::new();
    for field in DEPENDENCIES {
        if let Some(map) = manifest.get(field).and_then(Json::as_object) {
            for (key, wanted) in map {
                deps.push(key.clone());
                deps.extend(linked_folder(path, wanted));
                deps.extend(real_js_name(root, path, wanted));
            }
        }
    }
    Ok(Some(Member {
        path: path.to_owned(),
        name,
        kind,
        deps,
    }))
}

fn linked_folder(path: &str, wanted: &Json) -> Option<String> {
    let wanted = wanted.as_str()?;
    let (protocol, target) = wanted.split_once(':').unwrap_or(("", wanted));
    let is_folder = protocol.is_empty() && target.starts_with('.')
        || matches!(protocol, "file" | "link" | "portal");
    below(path, target)
        .filter(|_| is_folder)
        .map(|folder| format!("{FOLDER}{folder}"))
}

fn real_js_name(root: &Path, path: &str, wanted: &Json) -> Option<String> {
    let wanted = wanted.as_str()?;
    let named = |folder: PathBuf| {
        let manifest = json(&folder.join("package.json")).ok()??;
        Some(manifest.get("name")?.as_str()?.to_owned())
    };
    let (protocol, target) = match wanted.split_once(':') {
        Some(parts) => parts,
        None if wanted.starts_with('.') => ("file", wanted),
        None => return None,
    };
    let without_version = || {
        let end = target.rfind('@').filter(|at| *at > 0);
        end.and_then(|end| target.get(..end))
    };
    match protocol {
        "file" | "link" | "portal" => named(root.join(path).join(target)),
        "npm" => Some(without_version().unwrap_or(target).to_owned()),
        "workspace" => without_version()
            .map(str::to_owned)
            .or_else(|| named(root.join(path).join(target)))
            .or_else(|| named(root.join(target)).filter(|_| target.contains('/'))),
        _ => None,
    }
}

fn last_segment(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_owned()
}

fn js_kind(root: &Path, package: Option<&Json>) -> Kind {
    if let Some(manager) = package
        .and_then(|p| p.get("packageManager"))
        .and_then(Json::as_str)
    {
        for (prefix, kind) in [
            ("pnpm@", Kind::Pnpm),
            ("yarn@", Kind::Yarn),
            ("bun@", Kind::Bun),
            ("npm@", Kind::Npm),
        ] {
            if manager.starts_with(prefix) {
                return kind;
            }
        }
    }
    if root.join("bun.lock").exists() || root.join("bun.lockb").exists() {
        Kind::Bun
    } else if root.join("yarn.lock").exists() {
        Kind::Yarn
    } else if root.join("pnpm-lock.yaml").exists() {
        Kind::Pnpm
    } else {
        Kind::Npm
    }
}

fn workspace_patterns(workspaces: &Json) -> Vec<String> {
    if workspaces.is_array() {
        strings(Some(workspaces))
    } else {
        strings(workspaces.get("packages"))
    }
}

fn add_nested(root: &Path, paths: &mut Vec<String>) -> Result<()> {
    let mut at = 0;
    while let Some(path) = paths.get(at).cloned() {
        at += 1;
        let folder = root.join(&path);
        let manifest = json(&folder.join("package.json"))?;
        let Some(workspaces) = manifest.as_ref().and_then(|json| json.get("workspaces")) else {
            continue;
        };
        for nested in expand(&folder, &workspace_patterns(workspaces), "package.json")? {
            let nested = if path.is_empty() {
                nested
            } else {
                format!("{path}/{nested}")
            };
            if !paths.contains(&nested) {
                paths.push(nested);
            }
        }
    }
    Ok(())
}

const DEPENDENCIES: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

fn js(root: &Path, found: &mut Found) -> Result<()> {
    let package = json(&root.join("package.json"))?;
    let pnpm = read(&root.join("pnpm-workspace.yaml"))?;
    let (kind, patterns) = if let Some(text) = pnpm {
        let doc: serde_yaml_ng::Value =
            serde_yaml_ng::from_str(&text).context("invalid pnpm-workspace.yaml")?;
        let patterns = doc
            .get("packages")
            .and_then(serde_yaml_ng::Value::as_sequence)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            });
        (Kind::Pnpm, patterns)
    } else {
        let Some(workspaces) = package.as_ref().and_then(|p| p.get("workspaces")) else {
            return Ok(());
        };
        (
            js_kind(root, package.as_ref()),
            workspace_patterns(workspaces),
        )
    };
    _ = found.kinds.insert(kind);
    let mut paths = expand(root, &patterns, "package.json")?;
    if kind == Kind::Yarn && root.join(".yarnrc.yml").is_file() {
        add_nested(root, &mut paths)?;
    }
    for path in paths {
        if let Some(member) = js_member(root, &path, kind)? {
            found.members.push(member);
        }
    }
    if needs_the_root(package.as_ref(), &found.members) {
        found.members.extend(js_member(root, "", kind)?);
        found.adds_the_root = true;
    }
    drop(found.patterns.insert(kind, patterns));
    Ok(())
}

fn needs_the_root(package: Option<&Json>, members: &[Member]) -> bool {
    let Some(name) = package.and_then(|package| package.get("name")?.as_str()) else {
        return false;
    };
    let is_taken = |member: &Member| member.path.is_empty() || member.name == name;
    let is_the_root = |dep: &String| dep == FOLDER || dep == name;
    !members.iter().any(is_taken)
        && members
            .iter()
            .any(|member| member.deps.iter().any(is_the_root))
}

struct CargoDependency<'a> {
    key: &'a str,
    source: Option<&'a toml::Value>,
    base: &'a str,
}

impl CargoDependency<'_> {
    fn text(&self, field: &str) -> Option<&str> {
        self.source?.get(field)?.as_str()
    }

    fn name(&self) -> String {
        self.text("package").unwrap_or(self.key).to_owned()
    }

    fn folder(&self) -> Option<String> {
        below(self.base, self.text("path")?)
    }
}

#[derive(Clone, Copy)]
struct Shared<'a> {
    dependencies: Option<&'a toml::Value>,
    folder: &'a str,
}

impl<'a> Shared<'a> {
    fn of(manifest: Option<&'a toml::Table>, folder: &'a str) -> Self {
        let workspace = manifest.and_then(|manifest| manifest.get("workspace"));
        Self {
            dependencies: workspace.and_then(|workspace| workspace.get("dependencies")),
            folder,
        }
    }
}

fn cargo_deps<'a>(
    manifest: &'a toml::Table,
    member: &'a str,
    shared: Shared<'a>,
) -> Vec<CargoDependency<'a>> {
    let mut deps = Vec::new();
    let mut tables: Vec<&toml::Table> = vec![manifest];
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        tables.extend(targets.values().filter_map(toml::Value::as_table));
    }
    for table in tables {
        for field in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(map) = table.get(field).and_then(toml::Value::as_table) {
                for (key, value) in map {
                    let is_shared =
                        value.get("workspace").and_then(toml::Value::as_bool) == Some(true);
                    let source = if is_shared {
                        shared.dependencies.and_then(|shared| shared.get(key))
                    } else {
                        Some(value)
                    };
                    deps.push(CargoDependency {
                        key,
                        source,
                        base: if is_shared { shared.folder } else { member },
                    });
                }
            }
        }
    }
    deps
}

fn below(folder: &str, path: &str) -> Option<String> {
    if Path::new(path).has_root() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(path.split(['/', '\\'])) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_none_or(|last| *last == "..") => parts.push(part),
            ".." => _ = parts.pop(),
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

type CargoWorkspaces = BTreeMap<String, Option<toml::Table>>;

fn cargo_workspace_of(
    root: &Path,
    path: &str,
    known: &mut CargoWorkspaces,
) -> Result<Option<String>> {
    let highest = root.components().count();
    let is_there = |at: &String| {
        !at.is_empty() && at.split('/').filter(|part| *part == "..").count() < highest
    };
    let own = toml_file(&root.join(path).join("Cargo.toml"))?;
    let named = own
        .as_ref()
        .and_then(|own| own.get("package")?.get("workspace")?.as_str());
    let mut at = named.map_or_else(|| Some(path.to_owned()), |named| below(path, named));
    while let Some(folder) = at.filter(is_there) {
        if !known.contains_key(&folder) {
            let manifest = toml_file(&root.join(&folder).join("Cargo.toml"))?;
            let workspace = manifest.filter(|manifest| manifest.contains_key("workspace"));
            drop(known.insert(folder.clone(), workspace));
        }
        if known.get(&folder).is_some_and(Option::is_some) {
            return Ok(Some(folder));
        }
        at = below(&folder, "..");
    }
    Ok(None)
}

fn cargo_member(root: &Path, path: &str, shared: Shared<'_>) -> Result<Option<Member>> {
    let Some(manifest) = toml_file(&root.join(path).join("Cargo.toml"))? else {
        return Ok(None);
    };
    let name = manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str);
    Ok(name.map(|name| {
        let deps = cargo_deps(&manifest, path, shared);
        let folders = deps.iter().filter_map(CargoDependency::folder);
        let folders = folders.map(|folder| format!("{FOLDER}{folder}"));
        Member {
            path: path.to_owned(),
            name: name.to_owned(),
            kind: Kind::Cargo,
            deps: deps
                .iter()
                .map(CargoDependency::name)
                .chain(folders)
                .collect(),
        }
    }))
}

fn cargo(root: &Path, found: &mut Found) -> Result<()> {
    let Some(manifest) = toml_file(&root.join("Cargo.toml"))? else {
        return Ok(());
    };
    let Some(workspace) = manifest.get("workspace").and_then(toml::Value::as_table) else {
        return Ok(());
    };
    let list = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(toml::Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
    };
    let (members, excluded) = (list("members"), list("exclude"));
    let is_in = |folders: &[String], path: &str| {
        let mut folders = folders.iter().map(|folder| normalize(folder));
        folders.any(|folder| Path::new(path).starts_with(folder))
    };
    let is_member = |path: &str| !is_in(&excluded, path) || is_in(&members, path);
    let is_inside = |path: &str| !path.is_empty() && path.split('/').next() != Some("..");
    let shared = Shared::of(Some(&manifest), "");
    _ = found.kinds.insert(Kind::Cargo);
    let mut paths = expand(root, &members, "Cargo.toml")?;
    paths.retain(|path| is_member(path));
    if manifest.contains_key("package") && !paths.iter().any(String::is_empty) {
        paths.insert(0, String::new());
    }
    let mut known: BTreeSet<String> = paths.iter().cloned().collect();
    let mut left = std::collections::VecDeque::from(paths);
    while let Some(path) = left.pop_front() {
        let Some(member) = cargo_member(root, &path, shared)? else {
            continue;
        };
        for folder in member.folders() {
            if is_inside(folder) && is_member(folder) && known.insert(folder.to_owned()) {
                left.push_back(folder.to_owned());
            }
        }
        found.members.push(member);
    }
    let mut patterns = members;
    patterns.extend(excluded.into_iter().map(|path| format!("!{path}")));
    drop(found.patterns.insert(Kind::Cargo, patterns));
    Ok(())
}

pub(crate) fn go_directives(text: &str, keyword: &str) -> Vec<String> {
    go_lines(text, keyword)
        .into_iter()
        .filter_map(|line| Some(line.split_whitespace().next()?.trim_matches('"').to_owned()))
        .collect()
}

fn go_lines<'a>(text: &'a str, keyword: &str) -> Vec<&'a str> {
    let mut items = Vec::new();
    let mut block = false;
    for raw in text.lines() {
        let line = raw.split("//").next().unwrap_or_default().trim();
        if block {
            if line == ")" {
                block = false;
            } else if !line.is_empty() {
                items.push(line);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(keyword)
            && rest.starts_with([' ', '\t', '('])
        {
            let rest = rest.trim();
            if rest == "(" {
                block = true;
            } else if !rest.is_empty() {
                items.push(rest);
            }
        }
    }
    items
}

type Replaced = BTreeMap<String, String>;

fn replaced_by_folders(text: &str, path: &str) -> Replaced {
    let replaced = go_lines(text, "replace").into_iter().filter_map(|line| {
        let (module, target) = line.split_once("=>")?;
        let module = module.split_whitespace().next()?.trim_matches('"');
        let target = target.split_whitespace().next()?.trim_matches('"');
        let folder = below(path, target).filter(|_| target.starts_with('.'))?;
        Some((module.to_owned(), format!("{FOLDER}{folder}")))
    });
    replaced.collect()
}

fn go_member(root: &Path, path: &str, replaced: &Replaced) -> Result<Option<Member>> {
    let Some(module) = read(&root.join(path).join("go.mod"))? else {
        return Ok(None);
    };
    let Some(name) = go_directives(&module, "module").into_iter().next() else {
        return Ok(None);
    };
    let mut deps = go_directives(&module, "require");
    let folders: Vec<String> = deps
        .iter()
        .filter_map(|dep| replaced.get(dep).cloned())
        .collect();
    deps.extend(folders);
    Ok(Some(Member {
        path: path.to_owned(),
        name,
        kind: Kind::Go,
        deps,
    }))
}

fn go_folders(text: &str) -> Vec<String> {
    let folders = go_directives(text, "use").into_iter();
    let folders = folders.map(|folder| normalize(&folder));
    folders
        .map(|path| if path == "." { String::new() } else { path })
        .collect()
}

fn go_replaced(root: &Path, text: &str) -> Result<Replaced> {
    let mut replaced = Replaced::new();
    for path in go_folders(text) {
        if let Some(module) = read(&root.join(&path).join("go.mod"))? {
            replaced.extend(replaced_by_folders(&module, &path));
        }
    }
    replaced.extend(replaced_by_folders(text, ""));
    Ok(replaced)
}

fn go(root: &Path, found: &mut Found) -> Result<()> {
    let Some(text) = read(&root.join("go.work"))? else {
        return Ok(());
    };
    _ = found.kinds.insert(Kind::Go);
    let mut patterns = Vec::new();
    let replaced = go_replaced(root, &text)?;
    for path in go_folders(&text) {
        let Some(member) = go_member(root, &path, &replaced)? else {
            continue;
        };
        patterns.push(if path.is_empty() {
            ".".to_owned()
        } else {
            path
        });
        found.members.push(member);
    }
    drop(found.patterns.insert(Kind::Go, patterns));
    Ok(())
}

pub(crate) fn pep503(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if matches!(c, '-' | '_' | '.') {
            dash = true;
        } else {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

pub(crate) fn requirement_name(spec: &str) -> Option<String> {
    let spec = spec.trim_start();
    let end = spec
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(spec.len());
    let name = spec.get(..end)?.trim();
    (!name.is_empty()).then(|| pep503(name))
}

fn str_array(value: Option<&toml::Value>) -> Vec<&str> {
    value
        .and_then(toml::Value::as_array)
        .map_or_default(|items| items.iter().filter_map(toml::Value::as_str).collect())
}

fn grouped_specs(groups: Option<&toml::Value>) -> impl Iterator<Item = &str> {
    groups
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(toml::Table::values)
        .flat_map(|group| str_array(Some(group)))
}

pub(crate) fn python_deps(
    project: &toml::Table,
    manifest: &toml::Table,
    lock: Option<&toml::Table>,
) -> Vec<String> {
    let uv = manifest.get("tool").and_then(|tool| tool.get("uv"));
    let mut specs = str_array(project.get("dependencies"));
    specs.extend(grouped_specs(project.get("optional-dependencies")));
    specs.extend(grouped_specs(manifest.get("dependency-groups")));
    specs.extend(str_array(uv.and_then(|uv| uv.get("dev-dependencies"))));
    specs.extend(str_array(
        manifest
            .get("build-system")
            .and_then(|build| build.get("requires")),
    ));
    let mut deps: Vec<String> = specs.into_iter().filter_map(requirement_name).collect();
    if has_built_dependencies(project) {
        let sources = uv
            .and_then(|uv| uv.get("sources"))
            .and_then(toml::Value::as_table);
        deps.extend(
            project
                .get("name")
                .and_then(toml::Value::as_str)
                .and_then(|name| locked_deps(lock?, &pep503(name)))
                .unwrap_or_else(|| {
                    sources
                        .into_iter()
                        .flat_map(toml::Table::keys)
                        .map(|name| pep503(name))
                        .collect()
                }),
        );
    }
    deps
}

fn has_built_dependencies(project: &toml::Table) -> bool {
    str_array(project.get("dynamic"))
        .iter()
        .any(|field| matches!(*field, "dependencies" | "optional-dependencies"))
}

fn locked_deps(lock: &toml::Table, member: &str) -> Option<Vec<String>> {
    let package = lock.get("package")?.as_array()?.iter().find(|package| {
        package.get("name").and_then(toml::Value::as_str) == Some(member)
            && package
                .get("source")
                .is_some_and(|source| source.get("registry").is_none())
    })?;
    let extras = package
        .get("optional-dependencies")
        .and_then(toml::Value::as_table);
    Some(
        package
            .get("dependencies")
            .into_iter()
            .chain(extras.into_iter().flat_map(toml::Table::values))
            .filter_map(toml::Value::as_array)
            .flatten()
            .filter_map(|dep| dep.get("name")?.as_str())
            .map(str::to_owned)
            .collect(),
    )
}

pub(crate) fn name_in(manifest: &Path, text: &str) -> Option<String> {
    let of_toml = |part: &str| {
        let table: toml::Table = text.parse().ok()?;
        Some(table.get(part)?.get("name")?.as_str()?.to_owned())
    };
    match manifest.file_name()?.to_str()? {
        "package.json" | "project.json" => {
            let json: Json = serde_json::from_str(text).ok()?;
            Some(json.get("name")?.as_str()?.to_owned())
        }
        "Cargo.toml" => of_toml("package"),
        "pyproject.toml" => of_toml("project").map(|name| pep503(&name)),
        "go.mod" => go_directives(text, "module").into_iter().next(),
        _ => None,
    }
}

pub(crate) fn names(manifest: &str, text: &str, package: &str) -> bool {
    if manifest == "package.json" {
        let is_a_need = |(at, _): (usize, &str)| {
            let before = text.get(..at).unwrap_or_default();
            let after = text.get(at + package.len()..).unwrap_or_default();
            let is_a_key = || {
                let end = after.strip_prefix('"').map(str::trim_start);
                before.ends_with('"') && end.is_some_and(|end| end.starts_with(':'))
            };
            let is_an_alias = || before.ends_with(':') && after.starts_with(['@', '"']);
            is_a_key() || is_an_alias()
        };
        return text.match_indices(package).any(is_a_need);
    }
    let is_part = |sign: char| sign.is_alphanumeric() || matches!(sign, '-' | '_' | '/' | '@');
    let has = |text: &str, package: &str| {
        text.match_indices(package).any(|(at, _)| {
            let before = text.get(..at).and_then(|start| start.chars().next_back());
            let after = text.get(at + package.len()..);
            let after = after.and_then(|end| end.chars().next());
            !before.is_some_and(is_part) && !after.is_some_and(|sign| sign != '@' && is_part(sign))
        })
    };
    has(text, package) || has(&text.to_lowercase().replace(['_', '.'], "-"), package)
}

type Sources = BTreeMap<String, Vec<String>>;

fn uv_sources(manifest: &toml::Table, path: &str) -> Sources {
    let sources = manifest
        .get("tool")
        .and_then(|tool| tool.get("uv"))
        .and_then(|uv| uv.get("sources"))
        .and_then(toml::Value::as_table);
    let folders = |source: &toml::Value| {
        let single = std::slice::from_ref(source);
        source
            .as_array()
            .map_or(single, Vec::as_slice)
            .iter()
            .filter_map(|source| below(path, source.get("path")?.as_str()?))
            .map(|folder| format!("{FOLDER}{folder}"))
            .collect()
    };
    sources
        .into_iter()
        .flatten()
        .map(|(name, source)| (pep503(name), folders(source)))
        .collect()
}

fn uv_member<'l>(
    root: &Path,
    path: &str,
    shared: &Sources,
    lock: impl FnOnce() -> Option<&'l toml::Table>,
) -> Result<Option<Member>> {
    let Some(manifest) = toml_file(&root.join(path).join("pyproject.toml"))? else {
        return Ok(None);
    };
    let Some(project) = manifest.get("project").and_then(toml::Value::as_table) else {
        return Ok(None);
    };
    let Some(name) = project.get("name").and_then(toml::Value::as_str) else {
        return Ok(None);
    };
    let lock = has_built_dependencies(project).then(lock).flatten();
    let mut deps = python_deps(project, &manifest, lock);
    let own = uv_sources(&manifest, path);
    let folders: Vec<String> = deps
        .iter()
        .filter_map(|dep| own.get(dep).or_else(|| shared.get(dep)))
        .flatten()
        .cloned()
        .collect();
    deps.extend(folders);
    Ok(Some(Member {
        path: path.to_owned(),
        name: pep503(name),
        kind: Kind::Uv,
        deps,
    }))
}

fn uv_lock(root: &Path) -> Option<toml::Table> {
    read(&root.join("uv.lock")).ok()??.parse().ok()
}

fn uv(root: &Path, found: &mut Found) -> Result<()> {
    let Some(manifest) = toml_file(&root.join("pyproject.toml"))? else {
        return Ok(());
    };
    let Some(workspace) = manifest
        .get("tool")
        .and_then(|t| t.get("uv"))
        .and_then(|u| u.get("workspace"))
        .and_then(toml::Value::as_table)
    else {
        return Ok(());
    };
    let list = |key: &str| -> Vec<String> {
        workspace
            .get(key)
            .and_then(toml::Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
    };
    let mut patterns = list("members");
    patterns.extend(list("exclude").into_iter().map(|e| format!("!{e}")));
    _ = found.kinds.insert(Kind::Uv);
    let mut paths = expand(root, &patterns, "pyproject.toml")?;
    if manifest.contains_key("project") && !paths.iter().any(String::is_empty) {
        paths.insert(0, String::new());
    }
    let shared = uv_sources(&manifest, "");
    let lock = std::cell::LazyCell::new(|| uv_lock(root));
    for path in paths {
        found
            .members
            .extend(uv_member(root, &path, &shared, || lock.as_ref())?);
    }
    drop(found.patterns.insert(Kind::Uv, patterns));
    Ok(())
}

fn nx(root: &Path, found: &mut Found) -> Result<()> {
    if !root.join("nx.json").is_file() {
        return Ok(());
    }
    _ = found.tools.insert("nx");
    let mut walker = rasp_grep::ignore::WalkBuilder::new(root);
    _ = walker
        .hidden(true)
        .filter_entry(|entry| entry.file_name() != "node_modules" && entry.file_name() != "dist");
    let mut any = false;
    let mut implicit = Vec::new();
    for entry in crate::skipped::every(&walker)? {
        if entry.file_name() != "project.json" {
            continue;
        }
        let Some(dir) = entry.path().parent() else {
            continue;
        };
        let Some(project) = json(entry.path())? else {
            continue;
        };
        let path = relative(root, dir);
        let name = project
            .get("name")
            .and_then(Json::as_str)
            .map_or_else(|| last_segment(&path), str::to_owned);
        any = true;
        implicit.extend(Implicit::of(&project, found.members.len()));
        found.members.push(Member {
            path,
            name,
            kind: Kind::Nx,
            deps: Vec::new(),
        });
    }
    if any {
        _ = found.kinds.insert(Kind::Nx);
    }
    for (at, member) in found.members.iter().enumerate() {
        if member.kind.is_js() && member.kind != Kind::Nx {
            let manifest = json(&root.join(&member.path).join("package.json"))?;
            let own = manifest.as_ref().and_then(|manifest| manifest.get("nx"));
            implicit.extend(own.and_then(|own| Implicit::of(own, at)));
        }
    }
    let needs = implicit
        .iter()
        .map(|given| given.needs(&implicit, &found.members))
        .collect::<Result<Vec<_>>>()?;
    for (given, needs) in implicit.iter().zip(needs) {
        if let Some(member) = found.members.get_mut(given.member) {
            member.deps.extend(needs);
        }
    }
    Ok(())
}

#[derive(Debug)]
struct Implicit {
    member: usize,
    wanted: Vec<String>,
    tags: Vec<String>,
}

impl Implicit {
    fn of(project: &Json, member: usize) -> Option<Self> {
        let wanted = strings(project.get("implicitDependencies"));
        let tags = strings(project.get("tags"));
        (!wanted.is_empty() || !tags.is_empty()).then_some(Self {
            member,
            wanted,
            tags,
        })
    }

    fn needs(&self, all: &[Self], members: &[Member]) -> Result<Vec<String>> {
        let mut needed = BTreeSet::new();
        let mut unknown = Vec::new();
        for wanted in self.wanted.iter().filter(|name| !name.starts_with('!')) {
            let found = nx_projects(wanted, all, members)?;
            if found.is_empty() {
                unknown.push(wanted.clone());
            }
            needed.extend(found);
        }
        for wanted in self.wanted.iter().filter_map(|name| name.strip_prefix('!')) {
            for folder in nx_projects(wanted, all, members)? {
                _ = needed.remove(folder);
            }
        }
        let needed = members
            .iter()
            .filter(|member| member.kind.is_js() && needed.contains(member.path.as_str()))
            .map(|member| member.name.clone());
        Ok(unknown.into_iter().chain(needed).collect())
    }
}

fn nx_projects<'a>(
    wanted: &str,
    implicit: &[Implicit],
    members: &'a [Member],
) -> Result<BTreeSet<&'a str>> {
    let projects = || members.iter().filter(|member| member.kind.is_js());
    let fitting = |fits: &dyn Fn(&Member) -> bool| -> BTreeSet<&'a str> {
        projects()
            .filter(|member| fits(member))
            .map(|member| member.path.as_str())
            .collect()
    };
    let exact = fitting(&|member| member.name == wanted);
    if !exact.is_empty() {
        return Ok(exact);
    }
    let (kind, value) = wanted.split_once(':').unwrap_or(("", wanted));
    if value == "*" {
        return Ok(fitting(&|_| true));
    }
    let glob = GlobBuilder::new(value)
        .literal_separator(true)
        .build()
        .with_context(|| format!("bad project pattern `{wanted}` in `implicitDependencies`"))?
        .compile_matcher();
    let is_glob = value.contains(['*', '|', '{', '}', '(', ')', '[']);
    let is_part = |letter: Option<char>| {
        letter.is_some_and(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '@' | '-'))
    };
    let value = value.to_lowercase();
    let is_named = |member: &Member| {
        let name = member.name.to_lowercase();
        glob.is_match(&member.name)
            || !is_glob
                && name.match_indices(&value).any(|(at, _)| {
                    let (before, rest) = name.split_at(at);
                    !is_part(before.chars().next_back())
                        && !is_part(rest.chars().nth(value.chars().count()))
                })
    };
    let is_in_folder = |member: &Member| glob.is_match(&member.path);
    Ok(match kind {
        "tag" => implicit
            .iter()
            .filter(|project| project.tags.iter().any(|tag| glob.is_match(tag)))
            .filter_map(|project| members.get(project.member))
            .map(|member| member.path.as_str())
            .collect(),
        "directory" => fitting(&is_in_folder),
        "name" => fitting(&is_named),
        _ => {
            let named = fitting(&is_named);
            if named.is_empty() {
                fitting(&is_in_folder)
            } else {
                named
            }
        }
    })
}

pub(crate) fn declares(dir: &Path) -> bool {
    if dir.join("pnpm-workspace.yaml").is_file()
        || dir.join("go.work").is_file()
        || dir.join("nx.json").is_file()
    {
        return true;
    }
    let package = read(&dir.join("package.json"))
        .ok()
        .flatten()
        .is_some_and(|text| {
            serde_json::from_str::<Json>(&text).is_ok_and(|p| p.get("workspaces").is_some())
        });
    let cargo = read(&dir.join("Cargo.toml"))
        .ok()
        .flatten()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|t| t.contains_key("workspace"));
    let uv = read(&dir.join("pyproject.toml"))
        .ok()
        .flatten()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|t| {
            t.get("tool")
                .and_then(|t| t.get("uv"))
                .and_then(|u| u.get("workspace"))
                .is_some()
        });
    package || cargo || uv
}

pub(crate) fn find_root(start: &Path) -> Result<PathBuf> {
    let stop = crate::cli::git_toplevel(start).ok();
    let mut dir = Some(start);
    while let Some(current) = dir {
        if declares(current) {
            return Ok(current.to_path_buf());
        }
        if stop.as_deref() == Some(current) {
            break;
        }
        dir = current.parent();
    }
    bail!(
        "no workspace found from {}; rasp reads pnpm-workspace.yaml, package.json workspaces, Cargo.toml [workspace], go.work, uv [tool.uv.workspace] and nx.json",
        start.display()
    )
}

fn outside(root: &Path, members: &[Member]) -> Result<Vec<Member>> {
    let replaced = std::cell::LazyCell::new(|| {
        let text = read(&root.join("go.work")).ok().flatten();
        text.and_then(|text| go_replaced(root, &text).ok())
            .unwrap_or_default()
    });
    let shared = std::cell::LazyCell::new(|| {
        let manifest = toml_file(&root.join("pyproject.toml")).ok().flatten();
        manifest.map_or_default(|manifest| uv_sources(&manifest, ""))
    });
    let named = |member: &Member| -> Vec<(Kind, String)> {
        let folders = member
            .folders()
            .map(|folder| (member.kind, folder.to_owned()));
        folders.collect()
    };
    let known: BTreeSet<&str> = members.iter().map(|member| member.path.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut workspaces = CargoWorkspaces::new();
    let mut left: Vec<(Kind, String)> = members.iter().flat_map(named).collect();
    let mut found = Vec::new();
    while let Some((kind, path)) = left.pop() {
        let is_around = path.split('/').all(|part| matches!(part, "" | ".."));
        if is_around
            || known.contains(path.as_str())
            || !root.join(&path).is_dir()
            || !seen.insert((kind, path.clone()))
        {
            continue;
        }
        let member = match kind {
            Kind::Cargo => {
                let folder = cargo_workspace_of(root, &path, &mut workspaces)?;
                let workspace = folder
                    .as_ref()
                    .and_then(|folder| workspaces.get(folder)?.as_ref());
                let shared = Shared::of(workspace, folder.as_deref().unwrap_or_default());
                cargo_member(root, &path, shared)?
            }
            Kind::Go => go_member(root, &path, &replaced)?,
            Kind::Uv => uv_member(root, &path, &shared, || None)?,
            _ => js_member(root, &path, kind)?,
        };
        let member = member.unwrap_or_else(|| Member {
            name: last_segment(&path),
            path,
            kind,
            deps: Vec::new(),
        });
        left.extend(named(&member));
        found.push(member);
    }
    Ok(found)
}

pub(crate) fn scan(root: &Path) -> Result<Found> {
    let mut found = Found::default();
    js(root, &mut found)?;
    cargo(root, &mut found)?;
    go(root, &mut found)?;
    uv(root, &mut found)?;
    nx(root, &mut found)?;
    found.outside = outside(root, &found.members)?;
    if root.join("turbo.json").is_file() || root.join("turbo.jsonc").is_file() {
        _ = found.tools.insert("turbo");
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{go_directives, matches, pep503, requirement_name};

    #[test]
    fn parses_go_directives() {
        let work = "go 1.22\n\nuse (\n\t./api\n\t./lib // shared\n)\nuse ./tools\n";
        assert_eq!(
            go_directives(work, "use"),
            ["./api", "./lib", "./tools"],
            "use"
        );
        let module = "module example.com/api\n\nrequire example.com/lib v0.0.0\n";
        assert_eq!(
            go_directives(module, "module"),
            ["example.com/api"],
            "module"
        );
        assert_eq!(
            go_directives(module, "require"),
            ["example.com/lib"],
            "require"
        );
    }

    #[test]
    fn python_names_and_patterns() {
        assert_eq!(pep503("My_Pkg.Core"), "my-pkg-core", "pep503");
        assert_eq!(
            requirement_name("Foo_bar>=1; python_version>'3'").as_deref(),
            Some("foo-bar"),
            "req"
        );
        assert_eq!(
            requirement_name(" core [fast] >=1").as_deref(),
            Some("core"),
            "space in front"
        );
        let patterns = vec!["packages/*".to_owned(), "!packages/legacy".to_owned()];
        assert!(matches(&patterns, "packages/a"), "one level");
        assert!(!matches(&patterns, "packages/a/b"), "not nested");
        assert!(!matches(&patterns, "packages/legacy"), "negated");
    }
}
