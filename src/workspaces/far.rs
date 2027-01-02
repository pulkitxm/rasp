use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value as Json;

use super::detect::{pep503, read};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Far {
    Folder(PathBuf),
    File(PathBuf),
    Some { folder: PathBuf, glob: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Cargo,
    CargoConfig,
    Cmake,
    Composer,
    Deno,
    DotNet,
    Go,
    Gradle,
    Make,
    Maven,
    Named,
    Node,
    Pnpm,
    Pubspec,
    Python,
    Requirements,
    TypeScript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Any,
    Beside,
    Config,
    Glob,
    Project,
}

#[derive(Debug, Default)]
struct Above {
    crates: Vec<PathBuf>,
    shared_crates: BTreeMap<String, PathBuf>,
    packages: Vec<PathBuf>,
    package_names: BTreeMap<String, PathBuf>,
    modules: Vec<PathBuf>,
    python: BTreeMap<String, PathBuf>,
}

#[derive(Debug)]
struct Manifest {
    text: String,
    ways: Vec<(Way, String)>,
}

impl Manifest {
    fn of(path: &Path, format: Format, is_far: bool) -> Option<Arc<Self>> {
        let text = text_of(path)?;
        let leads = is_far || may_lead_away(format, &text);
        let ways = if leads {
            ways(format, &text, is_far)
        } else {
            Vec::new()
        };
        Some(Arc::new(Self { text, ways }))
    }
}

#[derive(Debug, Clone)]
struct Open {
    path: PathBuf,
    format: Format,
    counts_files: bool,
    manifest: Option<Arc<Manifest>>,
}

type Manifests = BTreeMap<PathBuf, Option<Arc<Manifest>>>;
type Direct = Arc<Vec<(&'static str, Open)>>;

#[derive(Debug, Default)]
pub(crate) struct Known {
    above: Mutex<BTreeMap<PathBuf, Arc<Above>>>,
    manifests: Mutex<Manifests>,
    direct: Mutex<BTreeMap<PathBuf, Direct>>,
}

impl Known {
    pub(crate) fn forget(&self) {
        self.all().clear();
        self.manifests().clear();
        self.direct().clear();
    }

    fn direct(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Direct>> {
        self.direct.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn direct_in(&self, top: &Path) -> Direct {
        if let Some(known) = self.direct().get(top) {
            return Arc::clone(known);
        }
        let there = DIRECT.iter().filter_map(|name| {
            let (path, format) = (top.join(name), format_of(name)?);
            let manifest = Some(Manifest::of(&path, format, false)?);
            let open = Open {
                path,
                format,
                counts_files: false,
                manifest,
            };
            Some((*name, open))
        });
        let found: Direct = Arc::new(there.collect());
        drop(self.direct().insert(top.to_path_buf(), Arc::clone(&found)));
        found
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Arc<Above>>> {
        self.above.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn manifests(&self) -> MutexGuard<'_, Manifests> {
        self.manifests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn far_manifest(&self, path: &Path, format: Format) -> Option<Arc<Manifest>> {
        if let Some(known) = self.manifests().get(path) {
            return known.clone();
        }
        let found = Manifest::of(path, format, true);
        drop(self.manifests().insert(path.to_path_buf(), found.clone()));
        found
    }

    fn above(&self, folder: &Path) -> Arc<Above> {
        let Some(parent) = folder.parent().filter(|_| !folder.join(".git").exists()) else {
            return Arc::default();
        };
        Arc::clone(
            self.all()
                .entry(parent.to_path_buf())
                .or_insert_with(|| Arc::new(Above::of(parent))),
        )
    }
}

const DIRECT: [&str; 22] = [
    "Cargo.toml",
    ".cargo/config.toml",
    "package.json",
    "pnpm-workspace.yaml",
    "go.mod",
    "go.work",
    "pyproject.toml",
    "requirements.txt",
    "composer.json",
    "settings.gradle",
    "settings.gradle.kts",
    "pom.xml",
    "pubspec.yaml",
    "Package.swift",
    "Gemfile",
    "Podfile",
    "mix.exs",
    "CMakeLists.txt",
    "Makefile",
    "deno.json",
    "deno.jsonc",
    "tsconfig.json",
];

fn format_of(path: &str) -> Option<Format> {
    let name = path.rsplit('/').next()?;
    let (_, ending) = name.rsplit_once('.').unwrap_or_default();
    match name {
        "Cargo.toml" => Some(Format::Cargo),
        "config.toml" if path.ends_with(".cargo/config.toml") => Some(Format::CargoConfig),
        "package.json" => Some(Format::Node),
        "pnpm-workspace.yaml" => Some(Format::Pnpm),
        "go.mod" | "go.work" => Some(Format::Go),
        "pyproject.toml" => Some(Format::Python),
        "composer.json" => Some(Format::Composer),
        "settings.gradle" | "settings.gradle.kts" | "build.gradle" | "build.gradle.kts" => {
            Some(Format::Gradle)
        }
        "pom.xml" => Some(Format::Maven),
        "pubspec.yaml" | "pubspec_overrides.yaml" => Some(Format::Pubspec),
        "Package.swift" | "Gemfile" | "gems.rb" | "Podfile" | "mix.exs" | "MODULE.bazel"
        | "build.zig.zon" => Some(Format::Named),
        "CMakeLists.txt" => Some(Format::Cmake),
        "Makefile" | "makefile" | "GNUmakefile" => Some(Format::Make),
        "deno.json" | "deno.jsonc" => Some(Format::Deno),
        _ => match ending {
            "json" if name.starts_with("tsconfig") || name.starts_with("jsconfig") => {
                Some(Format::TypeScript)
            }
            "txt" if name.starts_with("requirements") => Some(Format::Requirements),
            "csproj" | "fsproj" | "vbproj" => Some(Format::DotNet),
            _ => None,
        },
    }
}

fn text_of(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    read(path).ok().flatten()
}

fn toml_of(text: &str) -> Option<Json> {
    toml::from_str(text).ok()
}

fn yaml_of(text: &str) -> Option<Json> {
    serde_yaml_ng::from_str(text).ok()
}

fn join(folder: &Path, text: &str) -> PathBuf {
    let text = text.replace('\\', "/");
    let mut path = folder.to_path_buf();
    for part in Path::new(&text).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = path.pop(),
            _ => path.push(part),
        }
    }
    path
}

fn local(wanted: &str) -> Option<&str> {
    let start = wanted.find(['/', '.']).unwrap_or(wanted.len());
    let (protocol, target) = match wanted.split_once(':') {
        Some((protocol, target)) if protocol.len() < start => (protocol, target),
        _ => ("", wanted),
    };
    match protocol {
        "" => target.starts_with(['.', '/']).then_some(target),
        "file" | "link" | "portal" => Some(target.strip_prefix("//").unwrap_or(target)),
        "workspace" => target.starts_with("..").then_some(target),
        "patch" => {
            let (_, patch) = target.split_once('#')?;
            Some(patch.strip_prefix("~/").unwrap_or(patch))
        }
        _ => None,
    }
}

fn every_text<'j>(value: &'j Json, found: &mut Vec<&'j str>) {
    match value {
        Json::String(text) => found.push(text),
        Json::Array(items) => items.iter().for_each(|item| every_text(item, found)),
        Json::Object(map) => map.values().for_each(|item| every_text(item, found)),
        _ => {}
    }
}

fn texts(value: Option<&Json>) -> Vec<&str> {
    let mut found = Vec::new();
    if let Some(value) = value {
        every_text(value, &mut found);
    }
    found
}

fn below_keys<'j>(value: &'j Json, keys: &[&str], found: &mut Vec<&'j str>) {
    match value {
        Json::Array(items) => items.iter().for_each(|item| below_keys(item, keys, found)),
        Json::Object(map) => {
            for (key, inner) in map {
                let is_plain = inner.is_string() || inner.is_array();
                if keys.contains(&key.as_str()) && is_plain {
                    every_text(inner, found);
                } else {
                    below_keys(inner, keys, found);
                }
            }
        }
        _ => {}
    }
}

fn named_by_keys<'j>(value: &'j Json, keys: &[&str]) -> Vec<&'j str> {
    let mut found = Vec::new();
    below_keys(value, keys, &mut found);
    found
}

const DEPENDENCIES_OF_NODE: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

fn replaced_in_node(package: &Json) -> Vec<&str> {
    let of_pnpm = package.get("pnpm");
    let named = ["overrides", "resolutions", "patchedDependencies"].into_iter();
    named
        .flat_map(|field| {
            let below = of_pnpm.and_then(|pnpm| pnpm.get(field));
            let found = texts(package.get(field)).into_iter().chain(texts(below));
            found.filter_map(move |wanted| local_or_patch(wanted, field))
        })
        .collect()
}

fn replaced_in_pnpm(workspace: &Json) -> Vec<&str> {
    let fields = ["overrides", "catalog", "catalogs", "patchedDependencies"];
    let found = fields.into_iter().flat_map(|field| {
        let wanted = texts(workspace.get(field)).into_iter();
        wanted.filter_map(move |wanted| local_or_patch(wanted, field))
    });
    found.collect()
}

fn members_of_node(package: &Json) -> Vec<&str> {
    let workspaces = package.get("workspaces");
    texts(workspaces.map(|all| all.get("packages").unwrap_or(all)))
}

fn is_outside(pattern: &&str) -> bool {
    pattern.starts_with("..")
}

fn members_outside(folder: &Path, patterns: Vec<&str>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for pattern in patterns.into_iter().filter(is_outside) {
        let (start, glob) = fixed_folder(pattern);
        let start = join(folder, start);
        if glob.is_empty() {
            found.push(start);
        } else if glob.trim_end_matches('/') == "*" {
            let inner = rasp_write::folder_if_allowed(&start).into_iter();
            found.extend(inner.map(|entry| start.join(entry.file_name())));
        }
    }
    found
}

fn local_or_patch<'t>(wanted: &'t str, field: &str) -> Option<&'t str> {
    if field == "patchedDependencies" {
        Some(wanted)
    } else {
        local(wanted)
    }
}

fn go_folders(text: &str) -> Vec<&str> {
    let mut is_used = false;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        let wanted = if let Some((_, target)) = line.split_once("=>") {
            target
        } else if let Some(rest) = line.strip_prefix("use").filter(|_| !is_used) {
            is_used = rest.trim() == "(";
            rest
        } else if is_used {
            is_used = line != ")";
            line
        } else {
            continue;
        };
        let folder = wanted.split_whitespace().next().unwrap_or_default();
        let folder = folder.trim_matches('"');
        if folder.starts_with(['.', '/']) {
            found.push(folder);
        }
    }
    found
}

fn cargo_dependencies(manifest: &Json) -> impl Iterator<Item = (&String, &Json)> {
    let targets = manifest.get("target").and_then(Json::as_object);
    let tables = std::iter::once(manifest).chain(targets.into_iter().flat_map(|all| all.values()));
    tables
        .flat_map(|table| {
            let fields = ["dependencies", "dev-dependencies", "build-dependencies"];
            fields.map(|field| table.get(field).and_then(Json::as_object))
        })
        .flatten()
        .flatten()
}

fn quoted(line: &str) -> impl Iterator<Item = (&str, &str)> {
    let parts = || line.split(['"', '\'']);
    parts().zip(parts().skip(1))
}

fn named_path(line: &str) -> impl Iterator<Item = &str> {
    quoted(line).filter_map(|(before, text)| {
        let before = before.trim_end_matches([' ', '\t', ':', '=', '>', '(']);
        let word = before
            .rsplit(|sign: char| !sign.is_alphanumeric() && sign != '_')
            .next();
        (word == Some("path")).then_some(text)
    })
}

fn gradle(text: &str) -> Vec<(Way, String)> {
    const READS: [&str; 6] = [
        "apply",
        "fileTree",
        "files(",
        "includeBuild",
        "projectDir",
        "srcDir",
    ];
    let mut found = Vec::new();
    for line in text.lines().map(str::trim_start) {
        if line.starts_with("//") || line.starts_with('*') {
            continue;
        }
        if line.starts_with("includeFlat") {
            let names = quoted(line).map(|(_, name)| name);
            let names = names.filter(|name| name.starts_with(char::is_alphanumeric));
            found.extend(names.map(|name| (Way::Beside, format!("../{name}"))));
        } else if READS.iter().any(|word| line.contains(word)) {
            let paths = quoted(line).map(|(_, path)| {
                let places = [
                    "$projectDir/",
                    "${projectDir}/",
                    "$settingsDir/",
                    "$rootDir/",
                ];
                let mut places = places.iter().filter_map(|place| path.strip_prefix(place));
                places.next().unwrap_or(path)
            });
            let paths = paths.filter(|path| path.starts_with(".."));
            found.extend(paths.map(|path| (Way::Beside, path.to_owned())));
        }
    }
    found
}

fn cmake(text: &str) -> Vec<(Way, String)> {
    const READS: [&str; 4] = [
        "add_subdirectory",
        "include",
        "include_directories",
        "target_include_directories",
    ];
    let mut found = Vec::new();
    for line in text.lines() {
        let Some((command, arguments)) = line.trim().split_once('(') else {
            continue;
        };
        if !READS.contains(&command.trim().to_ascii_lowercase().as_str()) {
            continue;
        }
        for word in arguments.split([' ', '\t', '"', ')']) {
            let word = [
                "${CMAKE_CURRENT_SOURCE_DIR}/",
                "${CMAKE_CURRENT_LIST_DIR}/",
                "${PROJECT_SOURCE_DIR}/",
            ]
            .iter()
            .find_map(|place| word.strip_prefix(place))
            .unwrap_or(word);
            if word.starts_with("..") {
                found.push((Way::Beside, word.to_owned()));
            }
        }
    }
    found
}

fn make(text: &str) -> Vec<(Way, String)> {
    let included = text.lines().filter_map(|line| {
        let line = line.trim_start_matches(['-', 's']);
        line.strip_prefix("include ")
    });
    included
        .flat_map(str::split_whitespace)
        .filter(|path| path.starts_with(".."))
        .map(|path| (Way::Config, path.to_owned()))
        .collect()
}

fn in_umbrella(line: &str) -> Option<String> {
    let (before, _) = line.split_once("in_umbrella: true")?;
    let (_, name) = before.rsplit_once("{:")?;
    Some(format!("../{}", name.trim_end_matches([' ', ','])))
}

fn named_by_key(text: &str) -> Vec<(Way, String)> {
    let lines = text.lines();
    let lines = lines.filter(|line| !line.trim_start().starts_with(['#', '/']));
    lines
        .flat_map(|line| {
            let named = named_path(line).map(str::to_owned);
            named.chain(in_umbrella(line))
        })
        .map(|path| (Way::Any, path))
        .collect()
}

fn maven(text: &str) -> Vec<(Way, String)> {
    let between = |open: &'static str| {
        let mut parts = text.split(open);
        _ = parts.next();
        parts.filter_map(|part| Some(part.split_once('<')?.0.trim().to_owned()))
    };
    let mut found: Vec<(Way, String)> = between("<module>").map(|path| (Way::Any, path)).collect();
    found.extend(between("<relativePath>").map(|path| (Way::Config, path)));
    if text.contains("<parent>") && !text.contains("<relativePath") {
        found.push((Way::Config, "../pom.xml".to_owned()));
    }
    found
}

fn dot_net(text: &str) -> Vec<(Way, String)> {
    let mut found = Vec::new();
    for tag in text.split('<') {
        let way = if tag.starts_with("ProjectReference") {
            Way::Project
        } else if tag.starts_with("Import") {
            Way::Config
        } else {
            Way::Glob
        };
        for (before, path) in quoted(tag) {
            let is_named = ["Include=", "Project="]
                .iter()
                .any(|end| before.ends_with(end));
            let path = path
                .strip_prefix("$(MSBuildThisFileDirectory)")
                .unwrap_or(path);
            if is_named && path.starts_with("..") {
                found.push((way, path.replace('\\', "/")));
            }
        }
    }
    found
}

fn requirements(text: &str) -> Vec<(Way, String)> {
    let lines = text.lines().map(str::trim);
    let words = lines
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| line.split([' ', '\t', '=']));
    let words = words.map(|word| {
        let word = ["-e", "-r", "-c"]
            .iter()
            .find_map(|option| word.strip_prefix(option))
            .unwrap_or(word);
        word.split('[').next().unwrap_or(word)
    });
    words
        .filter_map(local)
        .map(|path| (Way::Any, path.to_owned()))
        .collect()
}

fn typescript(config: &Json, is_far: bool) -> Vec<(Way, String)> {
    let mut found: Vec<(Way, String)> = texts(config.get("extends"))
        .into_iter()
        .filter(|path| path.starts_with(['.', '/']))
        .map(|path| (Way::Config, path.to_owned()))
        .collect();
    if is_far {
        return found;
    }
    let references = config.get("references").into_iter();
    let references = references.flat_map(|all| named_by_keys(all, &["path"]));
    found.extend(references.map(|path| (Way::Project, path.to_owned())));
    let options = config.get("compilerOptions");
    let option = |name: &str| options.and_then(|options| options.get(name));
    let base = option("baseUrl").and_then(Json::as_str);
    let based = |path: &str| base.map_or_else(|| path.to_owned(), |base| format!("{base}/{path}"));
    let listed = texts(config.get("include")).into_iter();
    let listed = listed.chain(texts(config.get("files"))).map(str::to_owned);
    let listed = listed.chain(texts(option("rootDirs")).into_iter().map(str::to_owned));
    let listed = listed.chain(texts(option("paths")).into_iter().map(based));
    found.extend(listed.map(|path| (Way::Glob, path)));
    found
}

fn node(package: &Json) -> Vec<(Way, String)> {
    let needed = DEPENDENCIES_OF_NODE
        .iter()
        .flat_map(|field| texts(package.get(field)))
        .filter_map(local);
    needed
        .chain(replaced_in_node(package))
        .chain(members_of_node(package).into_iter().filter(is_outside))
        .map(|path| (Way::Any, path.to_owned()))
        .collect()
}

fn composer(package: &Json) -> Vec<(Way, String)> {
    let repositories = package.get("repositories").into_iter();
    repositories
        .flat_map(|all| {
            let values: Vec<&Json> = match all {
                Json::Array(items) => items.iter().collect(),
                Json::Object(map) => map.values().collect(),
                _ => Vec::new(),
            };
            values
        })
        .filter(|one| one.get("type").and_then(Json::as_str) == Some("path"))
        .filter_map(|one| one.get("url")?.as_str())
        .map(|path| (Way::Glob, path.to_owned()))
        .collect()
}

fn ways(format: Format, text: &str, is_far: bool) -> Vec<(Way, String)> {
    let any = |paths: Vec<&str>| {
        let paths = paths.into_iter();
        paths.map(|path| (Way::Any, path.to_owned())).collect()
    };
    let json = || crate::lenient_json::parse(text).unwrap_or_default();
    match format {
        Format::Cargo => any(named_by_keys(
            &toml_of(text).unwrap_or_default(),
            &["path", "build", "members"],
        )),
        Format::CargoConfig => any(named_by_keys(
            &toml_of(text).unwrap_or_default(),
            &["path", "paths"],
        )),
        Format::Node => node(&json()),
        Format::Pnpm => {
            let workspace = yaml_of(text).unwrap_or_default();
            let mut found = replaced_in_pnpm(&workspace);
            let members = texts(workspace.get("packages")).into_iter();
            found.extend(members.filter(is_outside));
            any(found)
        }
        Format::Go => any(go_folders(text)),
        Format::Python => {
            let manifest = toml_of(text).unwrap_or_default();
            let mut found = named_by_keys(&manifest, &["path", "members"]);
            let by_address = texts(Some(&manifest)).into_iter();
            let by_address = by_address.filter_map(|text| text.split_once("file:"));
            found.extend(
                by_address.map(|(_, path)| path.strip_prefix("//").unwrap_or(path).trim_end()),
            );
            any(found)
        }
        Format::Requirements => requirements(text),
        Format::Composer => composer(&json()),
        Format::Gradle => gradle(text),
        Format::Maven => maven(text),
        Format::Pubspec => any(named_by_keys(&yaml_of(text).unwrap_or_default(), &["path"])),
        Format::Named => named_by_key(text),
        Format::Make => make(text),
        Format::Cmake => cmake(text),
        Format::DotNet => dot_net(text),
        Format::Deno => {
            let config = json();
            let fields = ["imports", "links", "patch", "workspace", "importMap"];
            any(fields
                .iter()
                .flat_map(|field| texts(config.get(field)))
                .filter(|path| path.starts_with(['.', '/']))
                .collect())
        }
        Format::TypeScript => typescript(&json(), is_far),
    }
}

impl Above {
    fn of(folder: &Path) -> Self {
        let mut found = Self::default();
        let mut has = [false; 4];
        for folder in folder.ancestors() {
            let [has_cargo, has_node, has_go, has_python] = &mut has;
            if !*has_cargo {
                *has_cargo = found.add_cargo(folder);
            }
            found.add_cargo_config(folder);
            if !*has_node {
                *has_node = found.add_node(folder);
            }
            if !*has_go {
                *has_go = found.add_go(folder);
            }
            if !*has_python {
                *has_python = found.add_python(folder);
            }
            if folder.join(".git").exists() {
                break;
            }
        }
        found
    }

    fn add_cargo(&mut self, folder: &Path) -> bool {
        let Some(text) = text_of(&folder.join("Cargo.toml")) else {
            return false;
        };
        if !text.contains("workspace") {
            return false;
        }
        let Some(manifest) = toml_of(&text).filter(|found| found.get("workspace").is_some()) else {
            return false;
        };
        for field in ["patch", "replace"] {
            let replaced = manifest.get(field).into_iter();
            let replaced = replaced.flat_map(|all| named_by_keys(all, &["path"]));
            self.crates.extend(replaced.map(|path| join(folder, path)));
        }
        let shared = manifest
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies")?.as_object());
        let shared = shared.into_iter().flatten().filter_map(|(name, wanted)| {
            let path = wanted.get("path")?.as_str()?;
            Some((name.clone(), join(folder, path)))
        });
        self.shared_crates.extend(shared);
        true
    }

    fn add_cargo_config(&mut self, folder: &Path) {
        if let Some(config) =
            text_of(&folder.join(".cargo/config.toml")).and_then(|text| toml_of(&text))
        {
            let found = ["patch", "paths"].into_iter();
            let found = found.filter_map(|field| Some((field, config.get(field)?)));
            let paths = found.flat_map(|(field, value)| match field {
                "paths" => texts(Some(value)),
                _ => named_by_keys(value, &["path"]),
            });
            self.crates.extend(paths.map(|path| join(folder, path)));
        }
    }

    fn add_node(&mut self, folder: &Path) -> bool {
        let pnpm = text_of(&folder.join("pnpm-workspace.yaml"));
        let package = text_of(&folder.join("package.json"));
        if pnpm.is_none()
            && !package
                .as_ref()
                .is_some_and(|text| text.contains("\"workspaces\""))
        {
            return false;
        }
        if let Some(workspace) = pnpm.and_then(|text| yaml_of(&text)) {
            self.add_names(folder, texts(workspace.get("packages")));
            let replaced = replaced_in_pnpm(&workspace).into_iter();
            self.packages
                .extend(replaced.map(|path| join(folder, path)));
        }
        if let Some(package) = package.and_then(|text| crate::lenient_json::parse(&text)) {
            self.add_names(folder, members_of_node(&package));
            let replaced = replaced_in_node(&package).into_iter();
            self.packages
                .extend(replaced.map(|path| join(folder, path)));
        }
        true
    }

    fn add_names(&mut self, folder: &Path, members: Vec<&str>) {
        for member in members_outside(folder, members) {
            let text = text_of(&member.join("package.json")).unwrap_or_default();
            let package = crate::lenient_json::parse(&text).unwrap_or_default();
            if let Some(name) = package.get("name").and_then(Json::as_str) {
                drop(self.package_names.insert(name.to_owned(), member));
            }
        }
    }

    fn add_go(&mut self, folder: &Path) -> bool {
        let Some(work) = text_of(&folder.join("go.work")) else {
            return false;
        };
        let replaced = |folder: &Path, text: &str| {
            let lines = text.lines().filter(|line| line.contains("=>"));
            let lines: Vec<&str> = lines.collect();
            let found = lines.iter().flat_map(|line| go_folders(line));
            found
                .map(|path| join(folder, path))
                .collect::<Vec<PathBuf>>()
        };
        self.modules.extend(replaced(folder, &work));
        for used in go_folders(&work) {
            let used = join(folder, used);
            if let Some(module) = text_of(&used.join("go.mod")) {
                self.modules.extend(replaced(&used, &module));
            }
        }
        true
    }

    fn add_python(&mut self, folder: &Path) -> bool {
        let Some(text) = text_of(&folder.join("pyproject.toml")) else {
            return false;
        };
        if !text.contains("tool.uv") {
            return false;
        }
        let Some(manifest) = toml_of(&text) else {
            return false;
        };
        let Some(uv) = manifest.get("tool").and_then(|tool| tool.get("uv")) else {
            return false;
        };
        if let Some(sources) = uv.get("sources").and_then(Json::as_object) {
            for (name, source) in sources {
                let paths = named_by_keys(source, &["path"]).into_iter();
                let paths = paths.map(|path| (pep503(name), join(folder, path)));
                self.python.extend(paths);
            }
        }
        let members = texts(uv.get("workspace").and_then(|all| all.get("members")));
        for member in members_outside(folder, members) {
            let text = text_of(&member.join("pyproject.toml")).unwrap_or_default();
            let manifest = toml_of(&text).unwrap_or_default();
            let project = manifest.get("project");
            if let Some(name) = project.and_then(|project| project.get("name")?.as_str()) {
                drop(self.python.insert(pep503(name), member));
            }
        }
        uv.get("workspace").is_some()
    }

    fn is_empty(&self) -> bool {
        self.crates.is_empty()
            && self.shared_crates.is_empty()
            && self.packages.is_empty()
            && self.package_names.is_empty()
            && self.modules.is_empty()
            && self.python.is_empty()
    }

    fn for_crate(&self, text: &str) -> Vec<&PathBuf> {
        let Some(manifest) = toml_of(text).filter(|found| found.get("workspace").is_none()) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut has_others = false;
        for (name, wanted) in cargo_dependencies(&manifest) {
            let is_shared = wanted.get("workspace").and_then(Json::as_bool) == Some(true);
            let shared = self.shared_crates.get(name).filter(|_| is_shared);
            found.extend(shared);
            has_others |= shared.is_none() && wanted.get("path").is_none();
        }
        if has_others {
            found.extend(&self.crates);
        }
        found
    }

    fn for_manifest(&self, format: Format, text: &str) -> Vec<&PathBuf> {
        match format {
            Format::Cargo => self.for_crate(text),
            Format::Node if !(self.packages.is_empty() && self.package_names.is_empty()) => {
                let package = crate::lenient_json::parse(text).unwrap_or_default();
                let fields = DEPENDENCIES_OF_NODE.iter();
                let needed = fields.filter_map(|field| package.get(field)?.as_object());
                let needed: BTreeSet<&String> = needed.flat_map(|all| all.keys()).collect();
                let replaced = self.packages.iter().filter(|_| !needed.is_empty());
                let by_name = needed
                    .iter()
                    .filter_map(|name| self.package_names.get(*name));
                replaced.chain(by_name).collect()
            }
            Format::Go => {
                let has_any = text.contains("require");
                self.modules.iter().filter(|_| has_any).collect()
            }
            Format::Python if !self.python.is_empty() => {
                let manifest = toml_of(text).unwrap_or_default();
                let named: BTreeSet<String> = texts(Some(&manifest))
                    .into_iter()
                    .map(|text| {
                        let end = text.find(|sign: char| {
                            !sign.is_ascii_alphanumeric() && !matches!(sign, '-' | '_' | '.')
                        });
                        pep503(end.and_then(|end| text.get(..end)).unwrap_or(text))
                    })
                    .collect();
                let wanted = self.python.iter();
                let wanted = wanted.filter(|(name, _)| named.contains(*name));
                wanted.map(|(_, path)| path).collect()
            }
            _ => Vec::new(),
        }
    }
}

fn fixed_folder(path: &str) -> (&str, &str) {
    let Some(at) = path.find(['*', '?', '[', '{']) else {
        return (path, "");
    };
    let start = path.get(..at).unwrap_or_default();
    let end = start.rfind('/').map_or(0, |slash| slash + 1);
    path.split_at_checked(end).unwrap_or(("", path))
}

fn is_installed(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "node_modules")
}

fn config_file(path: &Path, format: Format) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let inside = match format {
        Format::Maven => path.join("pom.xml"),
        Format::TypeScript => {
            let mut named = path.as_os_str().to_owned();
            named.push(".json");
            let named = PathBuf::from(named);
            if named.is_file() {
                named
            } else {
                path.join("tsconfig.json")
            }
        }
        _ => return None,
    };
    inside.is_file().then_some(inside)
}

fn found_at(folder: &Path, format: Format, way: Way, text: &str) -> Option<Far> {
    if way == Way::Config {
        return config_file(&join(folder, text), format).map(Far::File);
    }
    if way == Way::Glob || text.contains('*') {
        let (start, glob) = fixed_folder(text);
        let start = join(folder, start);
        if is_installed(&start) || !start.is_dir() {
            return start.is_file().then_some(Far::File(start));
        }
        let glob = if glob.is_empty() { "**" } else { glob };
        return Some(Far::Some {
            folder: start,
            glob: glob.to_owned(),
        });
    }
    placed(join(folder, text), way)
}

fn placed(path: PathBuf, way: Way) -> Option<Far> {
    if path.is_file() {
        if way == Way::Project {
            return path.parent().map(|folder| Far::Folder(folder.to_owned()));
        }
        return Some(Far::File(path));
    }
    (path.is_dir() && !is_installed(&path)).then_some(Far::Folder(path))
}

fn may_lead_away(format: Format, text: &str) -> bool {
    let signs: &[&str] = match format {
        Format::Node | Format::TypeScript | Format::Composer | Format::Deno => {
            &["..", "\"/", "file:/", "link:/"]
        }
        _ => &[
            "..",
            "\"/",
            "'/",
            " /",
            "file:/",
            "link:/",
            "includeFlat",
            "in_umbrella",
            "<parent>",
        ],
    };
    signs.iter().any(|sign| text.contains(sign))
}

fn folder_of(path: &Path, format: Format) -> Option<&Path> {
    let folder = path.parent()?;
    if format == Format::CargoConfig {
        folder.parent()
    } else {
        Some(folder)
    }
}

pub(crate) fn named(top: &Path, files: &[String], has_all: bool, known: &Known) -> Vec<Far> {
    let mut left: VecDeque<Open> = VecDeque::new();
    for name in files {
        if let Some(format) = format_of(name) {
            let path = top.join(name);
            left.push_back(Open {
                manifest: Manifest::of(&path, format, false),
                path,
                format,
                counts_files: true,
            });
        }
    }
    if !has_all {
        for (name, open) in known.direct_in(top).iter() {
            if !files.iter().any(|file| file == name) {
                left.push_back(open.clone());
            }
        }
    }
    let above = (!left.is_empty()).then(|| known.above(top));
    let above = above.filter(|above| !above.is_empty());
    let mut found = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut own = left.len();
    while let Some(open) = left.pop_front() {
        let Open {
            path,
            format,
            counts_files,
            manifest,
        } = open;
        let is_far = own == 0;
        own = own.saturating_sub(1);
        let Some(manifest) = manifest else {
            continue;
        };
        let Some(folder) = folder_of(&path, format) else {
            continue;
        };
        if let Some(above) = above.as_ref().filter(|_| !is_far) {
            let wanted = above.for_manifest(format, &manifest.text).into_iter();
            found.extend(wanted.filter_map(|path| placed(path.clone(), Way::Any)));
        }
        for (way, text) in &manifest.ways {
            let Some(far) = found_at(folder, format, *way, text) else {
                continue;
            };
            if *way == Way::Beside && matches!(&far, Far::Folder(folder) if top.starts_with(folder))
            {
                continue;
            }
            if let Far::File(file) = &far
                && !file.starts_with(top)
                && seen.insert(file.clone())
            {
                left.push_back(Open {
                    path: file.clone(),
                    format,
                    counts_files,
                    manifest: known.far_manifest(file, format),
                });
            }
            if counts_files || matches!(far, Far::Folder(_)) {
                _ = found.insert(far);
            }
        }
    }
    let is_outside = |far: &Far| match far {
        Far::Folder(path) | Far::File(path) | Far::Some { folder: path, .. } => {
            !path.starts_with(top)
        }
    };
    found.into_iter().filter(is_outside).collect()
}

#[derive(Debug, Default)]
pub(crate) struct Reach {
    known: Known,
    named: BTreeMap<PathBuf, Vec<Far>>,
}

impl Reach {
    fn named(&mut self, folder: &Path) -> Vec<Far> {
        if let Some(named) = self.named.get(folder) {
            return named.clone();
        }
        let found = named(folder, &DIRECT.map(str::to_owned), true, &self.known);
        drop(self.named.insert(folder.to_path_buf(), found.clone()));
        found
    }

    pub(crate) fn of(&mut self, package: &Path) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        let mut left = self.named(package);
        while let Some(far) = left.pop() {
            match far {
                Far::File(path) | Far::Some { folder: path, .. } => _ = found.insert(path),
                Far::Folder(path) => {
                    if path != package && found.insert(path.clone()) {
                        left.extend(self.named(&path));
                    }
                }
            }
        }
        found
    }
}
