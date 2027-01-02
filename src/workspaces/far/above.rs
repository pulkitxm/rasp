use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as Json;

use super::manifests::PARTS_OF_NODE;
use super::manifests::{self, Format, Project};
use super::{
    Aliases, Known, Members, Place, Reader, Sources, Why, every_file, holds_a_package,
    is_of_the_system, read, real, without,
};
use crate::workspaces::{self, detect};

const OF_DOT_NET: [&str; 10] = [
    ".globalconfig",
    "NuGet.Config",
    "Nuget.Config",
    "Directory.Build.props",
    "Directory.Build.targets",
    "Directory.Packages.props",
    "Directory.Build.rsp",
    "global.json",
    "NuGet.config",
    "nuget.config",
];

pub(super) fn is_of_dot_net(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| OF_DOT_NET.iter().any(|known| name == *known))
}

fn is_a_solution(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end == "sln" || end == "slnx")
}

type Searched = (fn(Format) -> bool, &'static [&'static str]);

const FOUND_BY_SEARCH: [Searched; 8] = [
    (
        |_| true,
        &[
            ".editorconfig",
            ".gitignore",
            ".ignore",
            ".mise.toml",
            ".tool-versions",
            "mise.toml",
        ],
    ),
    (
        |format| matches!(format, Format::Node | Format::TypeScript),
        &[
            ".babelrc*",
            ".cspell.json",
            ".browserslistrc",
            ".eslintignore",
            ".eslintrc",
            ".eslintrc.cjs",
            ".eslintrc.js",
            ".eslintrc.json",
            ".eslintrc.yaml",
            ".eslintrc.yml",
            ".mocharc*",
            ".node-version",
            ".npmrc",
            ".nvmrc",
            ".oxfmtrc*",
            ".oxlintrc*",
            ".pnpmfile.cjs",
            ".postcssrc*",
            ".prettierignore",
            ".prettierrc*",
            ".stylelintrc*",
            ".yarnrc.yml",
            "babel.config.*",
            "biome.json*",
            "cspell.config.*",
            "cspell.json",
            "eslint.config.*",
            "postcss.config.*",
            "prettier.config.*",
            "stylelint.config.*",
            "tsdown.config.*",
            "tsup.config.*",
            "vite.config.*",
            "vitest.config.*",
            "vitest.workspace.*",
        ],
    ),
    (
        |format| matches!(format, Format::Python | Format::Requirements),
        &[
            ".flake8",
            ".mypy.ini",
            ".python-version",
            ".ruff.toml",
            "conftest.py",
            "mypy.ini",
            "pyproject.toml",
            "pyrightconfig.json",
            "pytest.ini",
            "ruff.toml",
            "setup.cfg",
            "tox.ini",
        ],
    ),
    (|format| matches!(format, Format::Go), &[".golangci.*"]),
    (
        |format| matches!(format, Format::Dart),
        &["analysis_options.yaml"],
    ),
    (
        |format| match format {
            Format::Maven => true,
            Format::Code(language) => matches!(language.marks, super::code::Marks::Dollar),
            _ => false,
        },
        &[".java-version", "lombok.config"],
    ),
    (
        |format| matches!(format, Format::CMake | Format::Make),
        &[".clang-format", ".clang-tidy"],
    ),
    (
        |format| matches!(format, Format::Code(language) if language.comment == "#"),
        &[".rspec", ".rubocop.yml", ".ruby-version"],
    ),
];

const SETTINGS_OF_RUSH: [&str; 7] = [
    "rush.json",
    "common/config/rush/.npmrc",
    "common/config/rush/.pnpmfile.cjs",
    "common/config/rush/common-versions.json",
    "common/config/rush/pnpm-config.json",
    "common/config/rush/pnpm-lock.yaml",
    "common/config/rush/version-policies.json",
];

const SETTINGS_OF_RUST: [[&str; 2]; 3] = [
    ["rust-toolchain", "rust-toolchain.toml"],
    [".clippy.toml", "clippy.toml"],
    [".rustfmt.toml", "rustfmt.toml"],
];

fn is_named(wanted: &str, name: &str) -> bool {
    wanted
        .strip_suffix('*')
        .map_or(wanted == name, |start| name.starts_with(start))
}

const OF_GRADLE: [&str; 6] = [
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
    "gradle.properties",
    "gradle",
];

fn strings(line: &str) -> Vec<&str> {
    let quote = if line.contains('"') { '"' } else { '\'' };
    line.split(quote).skip(1).step_by(2).collect()
}

fn camel(name: &str) -> String {
    let mut parts = name.split(['-', '_']);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut signs = part.chars();
        out.extend(signs.next().into_iter().flat_map(char::to_uppercase));
        out.push_str(signs.as_str());
    }
    out
}

fn for_subprojects(build: &str) -> String {
    let mut found = String::new();
    let mut rest = build;
    while let Some((_, after)) = rest.split_once("projects") {
        rest = after;
        let line = after.split_once('{');
        let Some((_, inner)) = line.filter(|(before, _)| !before.contains('\n')) else {
            continue;
        };
        let mut depth = 1_usize;
        let end = inner.find(|sign: char| {
            match sign {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        found.push_str(inner.get(..end.unwrap_or(inner.len())).unwrap_or_default());
        found.push('\n');
    }
    found
}

fn plugin_of_gradle(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let ends = [".gradle.kts", ".gradle"].iter();
    let name = ends.filter_map(|end| name.strip_suffix(end)).next()?;
    let is_source = path
        .parent()?
        .components()
        .any(|part| part.as_os_str() == "src");
    (is_source && !matches!(name, "build" | "settings")).then(|| name.to_owned())
}

fn projects_of_gradle(settings: &str, folder: &Path) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    let mut held: BTreeMap<&str, String> = BTreeMap::new();
    for line in settings.lines() {
        let named = strings(line);
        if let Some((start, rest)) = line.split_once('=')
            && rest.trim_start().starts_with("project(")
            && !line.contains("projectDir")
            && let (Some(variable), [project]) = (start.split_whitespace().last(), named.as_slice())
        {
            drop(held.insert(variable, project.trim_start_matches(':').to_owned()));
        }
        if line.contains("projectDir") {
            let variable = line.trim_start().split('.').next().unwrap_or_default();
            if let ([path], Some(name)) = (named.as_slice(), held.get(variable)) {
                drop(found.insert(name.clone(), folder.join(path)));
                continue;
            }
            if let [project, .., path] = named.as_slice() {
                let name = project.trim_start_matches(':').to_owned();
                let path = [
                    "$rootDir/",
                    "${rootDir}/",
                    "$settingsDir/",
                    "${settingsDir}/",
                ]
                .iter()
                .find_map(|start| path.strip_prefix(start))
                .unwrap_or(path);
                drop(found.insert(name, folder.join(path)));
            }
            continue;
        }
        for name in named {
            let name = name.trim_start_matches(':');
            let at = folder.join(name.replace(':', "/"));
            if !name.is_empty() && at.is_dir() {
                _ = found.entry(name.to_owned()).or_insert(at);
            }
        }
    }
    found
}

pub(super) fn expanded(folder: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut found = vec![folder.to_path_buf()];
    for part in pattern.split('/').filter(|part| !matches!(*part, "" | ".")) {
        if part == "**" {
            let mut left = found.clone();
            while let Some(folder) = left.pop() {
                let inner = rasp_write::folder_if_allowed(&folder).into_iter();
                let inner: Vec<PathBuf> = inner
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .filter(|entry| {
                        entry.file_name() != "node_modules" && entry.file_name() != ".git"
                    })
                    .map(|entry| entry.path())
                    .collect();
                found.extend(inner.iter().cloned());
                left.extend(inner);
            }
            continue;
        }
        let Some(names) = part
            .contains(['*', '?', '[', '{'])
            .then(|| globset::Glob::new(part).ok())
            .flatten()
        else {
            for folder in &mut found {
                folder.push(part);
            }
            continue;
        };
        let names = names.compile_matcher();
        found = found
            .iter()
            .flat_map(|folder| rasp_write::folder_if_allowed(folder))
            .filter(|entry| names.is_match(entry.file_name()))
            .map(|entry| entry.path())
            .collect();
    }
    found
}

fn keys_of(json: &Json, parts: &[&str]) -> Vec<String> {
    parts
        .iter()
        .filter_map(|part| json.get(part)?.as_object())
        .flat_map(|all| all.keys().cloned())
        .collect()
}

fn shared_crates(manifest: &toml::Table, found: &mut BTreeSet<String>) {
    for (name, value) in manifest {
        if let Some(table) = value.as_table() {
            if table.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                _ = found.insert(name.clone());
            }
            shared_crates(table, found);
        }
    }
}

#[derive(Debug, Default)]
struct Wanted {
    folders: Vec<String>,
    of_the_workspace: Vec<String>,
}

const READ_WHOLE: [&str; 11] = [
    "CMakeLists.txt",
    "Package.swift",
    "binding.gyp",
    "build.gradle",
    "build.gradle.kts",
    "composer.json",
    "package.json",
    "pom.xml",
    "pubspec.yaml",
    "pyproject.toml",
    "setup.py",
];

const OF_TESTS_IN_GO: [&str; 2] = ["!**/*_test.go", "!**/testdata/**"];

const OF_TESTS_IN_CARGO: [&str; 4] = ["!*.md", "!benches/**", "!examples/**", "!tests/**"];

pub(crate) fn is_of_tests(input: &str) -> bool {
    OF_TESTS_IN_GO.contains(&input) || OF_TESTS_IN_CARGO.contains(&input)
}

fn members_of_cargo(folder: &Path, table: &toml::Table) -> Vec<PathBuf> {
    let listed = |name: &str| -> Vec<&str> {
        let all = table
            .get("workspace")
            .and_then(|workspace| workspace.get(name)?.as_array());
        let all = all.into_iter().flatten();
        all.filter_map(toml::Value::as_str).collect()
    };
    let left_out: Vec<PathBuf> = listed("exclude")
        .into_iter()
        .map(|path| folder.join(path))
        .collect();
    let members = listed("members").into_iter();
    let members = members.flat_map(|pattern| expanded(folder, pattern));
    let members = members
        .filter(|path| !left_out.iter().any(|out| path.starts_with(out)))
        .filter(|path| path.join("Cargo.toml").is_file());
    let mut members: Vec<PathBuf> = members
        .filter_map(|path| Some(path.strip_prefix(folder).ok()?.to_path_buf()))
        .collect();
    members.sort();
    members.dedup();
    members
}

fn is_from_elsewhere(manifest: &toml::Table, found: &mut Wanted) -> bool {
    let mut is_one = false;
    for (name, value) in manifest {
        let Some(table) = value.as_table() else {
            continue;
        };
        if !name.ends_with("dependencies") {
            is_one |= name != "package" && is_from_elsewhere(table, found);
            continue;
        }
        for (name, wanted) in table {
            if let Some(path) = wanted.get("path").and_then(toml::Value::as_str) {
                found.folders.push(path.to_owned());
            } else if wanted.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                found.of_the_workspace.push(name.clone());
            } else {
                is_one = true;
            }
        }
    }
    is_one
}

impl Known {
    fn takes_crates_from_elsewhere(&self, crates: &[(PathBuf, toml::Table)]) -> bool {
        let of_a_crate = |(folder, table): &(PathBuf, toml::Table)| {
            let known = self.memory(|memory| {
                let known = &memory.takes_crates_from_elsewhere;
                known.get(folder).copied()
            });
            known.unwrap_or_else(|| self.crate_takes_from_elsewhere(folder, table))
        };
        crates.iter().any(of_a_crate)
    }

    fn crate_takes_from_elsewhere(&self, start: &Path, table: &toml::Table) -> bool {
        let mut seen: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
        drop(seen.insert(start.to_path_buf(), None));
        let mut left = vec![(start.to_path_buf(), Arc::new(table.clone()))];
        let mut found = None;
        while let Some((folder, table)) = left.pop() {
            let known = self.memory(|memory| {
                let known = &memory.takes_crates_from_elsewhere;
                known.get(&folder).copied()
            });
            let paths = match known {
                Some(true) => None,
                Some(false) => Some(Vec::new()),
                None => self.folders_of_crates(&folder, &table),
            };
            let Some(paths) = paths else {
                found = Some(folder);
                break;
            };
            for next in paths.iter().filter_map(|path| real(path)) {
                if seen.contains_key(&next) {
                    continue;
                }
                if let Some(table) = self.toml(&next.join("Cargo.toml")) {
                    drop(seen.insert(next.clone(), Some(folder.clone())));
                    left.push((next, table));
                }
            }
        }
        let is_one = found.is_some();
        self.memory(|memory| {
            let known = &mut memory.takes_crates_from_elsewhere;
            if !is_one {
                known.extend(seen.keys().map(|folder| (folder.clone(), false)));
            }
            while let Some(folder) = found.take() {
                found = seen.get(&folder).cloned().flatten();
                _ = known.insert(folder, true);
            }
        });
        is_one
    }

    fn folders_of_crates(&self, folder: &Path, table: &toml::Table) -> Option<Vec<PathBuf>> {
        let mut wanted = Wanted::default();
        if is_from_elsewhere(table, &mut wanted) {
            return None;
        }
        let mut paths: Vec<PathBuf> = wanted
            .folders
            .iter()
            .map(|path| folder.join(path))
            .collect();
        if wanted.of_the_workspace.is_empty() {
            return Some(paths);
        }
        let named = table
            .get("package")
            .and_then(|package| package.get("workspace"));
        let named = named.and_then(toml::Value::as_str);
        let named = named.and_then(|named| real(&folder.join(named)));
        let above = folder.ancestors().map(Path::to_path_buf);
        let (root, shared) = named.into_iter().chain(above).find_map(|folder| {
            let table = self.toml(&folder.join("Cargo.toml"))?;
            let workspace = table.get("workspace")?.clone();
            Some((folder, workspace))
        })?;
        let shared = shared.get("dependencies")?;
        for name in &wanted.of_the_workspace {
            paths.push(root.join(shared.get(name)?.get("path")?.as_str()?));
        }
        Some(paths)
    }

    fn settings_in(&self, folder: &Path) -> Arc<[String]> {
        if let Some(known) = self.memory(|memory| memory.settings_in.get(folder).cloned()) {
            return known;
        }
        let mut found: Vec<String> = rasp_write::folder_if_allowed(folder)
            .into_iter()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| {
                let mut all = FOUND_BY_SEARCH.iter().flat_map(|(_, names)| *names);
                all.any(|wanted| is_named(wanted, name)) && folder.join(name).is_file()
            })
            .collect();
        found.sort();
        let found: Arc<[String]> = found.into();
        drop(self.memory(|memory| {
            let known = &mut memory.settings_in;
            known.insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn text(&self, path: &Path) -> Option<Arc<str>> {
        if let Some(known) = self.memory(|memory| memory.texts.get(path).cloned()) {
            return known;
        }
        let found: Option<Arc<str>> = read(path).map(Arc::from);
        drop(self.memory(|memory| memory.texts.insert(path.to_path_buf(), found.clone())));
        found
    }

    fn plugins_of_gradle(&self, folder: &Path, settings: &str) -> Arc<[(String, String)]> {
        if let Some(known) = self.memory(|memory| memory.plugins_of_gradle.get(folder).cloned()) {
            return known;
        }
        let included = settings
            .lines()
            .filter(|line| line.contains("includeBuild"))
            .flat_map(strings);
        let found: Arc<[(String, String)]> = included
            .chain(["buildSrc"])
            .map(|name| folder.join(name))
            .filter(|folder| folder.is_dir())
            .flat_map(|folder| every_file(&folder, &BTreeSet::new()))
            .filter_map(|path| Some((plugin_of_gradle(&path)?, read(&path)?)))
            .collect();
        drop(self.memory(|memory| {
            let known = &mut memory.plugins_of_gradle;
            known.insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn manifests_of_crates(&self, folder: &Path, root: &toml::Table) -> Arc<[String]> {
        let known = self.memory(|memory| memory.manifests_of_crates.get(folder).cloned());
        if let Some(known) = known {
            return known;
        }
        let found = members_of_cargo(folder, root).into_iter().map(|path| {
            let path = path.join("Cargo.toml");
            path.to_string_lossy().replace('\\', "/")
        });
        let found: Arc<[String]> = found.collect();
        drop(self.memory(|memory| {
            let known = &mut memory.manifests_of_crates;
            known.insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    pub(crate) fn left_aside(&self, dir: &Path) -> Arc<[String]> {
        if let Some(known) = self.memory(|memory| memory.left_aside.get(dir).cloned()) {
            return known;
        }
        let found: Arc<[String]> = self.unread_by_others(dir).unwrap_or_default().into();
        drop(self.memory(|memory| {
            let known = &mut memory.left_aside;
            known.insert(dir.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn unread_by_others(&self, dir: &Path) -> Option<Vec<String>> {
        let has = |name: &&str| dir.join(name).is_file();
        let (is_a_crate, is_a_module) = (has(&"Cargo.toml"), has(&"go.mod"));
        if is_a_crate == is_a_module || READ_WHOLE.iter().any(|name| has(name)) {
            return None;
        }
        if is_a_module {
            return Some(OF_TESTS_IN_GO.map(str::to_owned).to_vec());
        }
        let table = self.toml(&dir.join("Cargo.toml"))?;
        let part = |part: &str, name: &str| table.get(part)?.get(name)?.as_str();
        let chosen = [part("lib", "path"), part("package", "build")];
        let is_plain = chosen.iter().flatten().all(|path| {
            let path = path.trim_start_matches("./");
            !path.contains("..")
                && !["tests/", "benches/", "examples/"]
                    .iter()
                    .any(|folder| path.starts_with(folder))
        });
        if !is_plain {
            return None;
        }
        let mut found = OF_TESTS_IN_CARGO.map(str::to_owned).to_vec();
        if table.contains_key("workspace") {
            let members = members_of_cargo(dir, &table).into_iter();
            let members = members.filter(|path| !path.as_os_str().is_empty());
            found.extend(members.map(|path| without(&path)));
        }
        Some(found)
    }

    fn package_of_go(&self, folder: &Path, module: &str) -> Arc<PackageOfGo> {
        if let Some(known) = self.memory(|memory| memory.packages_of_go.get(folder).cloned()) {
            return known;
        }
        let found = Arc::new(PackageOfGo::read(folder, module));
        drop(self.memory(|memory| {
            let known = &mut memory.packages_of_go;
            known.insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn gems_in(&self, folder: &Path) -> Arc<BTreeMap<String, PathBuf>> {
        if let Some(known) = self.memory(|memory| memory.gems_in.get(folder).cloned()) {
            return known;
        }
        let specs = ["*.gemspec", "*/*.gemspec", "*/*/*.gemspec"];
        let specs = specs.iter().flat_map(|pattern| expanded(folder, pattern));
        let found = specs.filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_owned();
            Some((name, path.parent()?.to_path_buf()))
        });
        let found: Arc<BTreeMap<String, PathBuf>> = Arc::new(found.collect());
        drop(self.memory(|memory| {
            let known = &mut memory.gems_in;
            known.insert(folder.to_path_buf(), Arc::clone(&found))
        }));
        found
    }

    fn workspace_of_go(&self, path: &Path) -> Arc<GoWorkspace> {
        if let Some(known) = self.memory(|memory| memory.modules_of_go.get(path).cloned()) {
            return known;
        }
        let found = Arc::new(GoWorkspace::read(path));
        drop(self.memory(|memory| {
            let known = &mut memory.modules_of_go;
            known.insert(path.to_path_buf(), Arc::clone(&found))
        }));
        found
    }
}

#[derive(Debug, Default)]
pub(super) struct PackageOfGo {
    imports: BTreeSet<String>,
    needs_its_folders: bool,
}

impl PackageOfGo {
    fn read(folder: &Path, module: &str) -> Self {
        let mut found = Self::default();
        for entry in rasp_write::folder_if_allowed(folder) {
            let path = entry.path();
            if path.extension().is_none_or(|end| end != "go") {
                continue;
            }
            let text = read(&path).unwrap_or_default();
            found.needs_its_folders |= text.contains("go:embed") || text.contains("\"C\"");
            let names = text.split('"').skip(1).step_by(2);
            let names = names.filter(|name| name.starts_with(module));
            found.imports.extend(names.map(str::to_owned));
        }
        found
    }
}

fn gems_wanted_by(text: &str) -> impl Iterator<Item = String> {
    let lines = text.lines().filter(|line| line.contains("dependency"));
    lines.filter_map(|line| Some((*strings(line).first()?).to_owned()))
}

#[derive(Debug, Default)]
pub(super) struct GoWorkspace {
    modules: Arc<Aliases>,
    replaced: BTreeMap<String, PathBuf>,
    manifests: Vec<String>,
}

fn replaced_below(folder: &Path, text: &str) -> impl Iterator<Item = (String, PathBuf)> {
    let replaced = manifests::replaced_in_go(text).into_iter();
    replaced.map(|(module, path)| (module, folder.join(path)))
}

impl GoWorkspace {
    fn read(path: &Path) -> Self {
        let text = read(path).unwrap_or_default();
        let folder = path.parent().unwrap_or(path);
        let mut modules = Aliases {
            sources: Sources::Go,
            ..Aliases::default()
        };
        let mut found = Self::default();
        for used in manifests::used_by_go(&text) {
            let Some(target) = real(&folder.join(&used)) else {
                continue;
            };
            for name in ["go.mod", "go.sum"] {
                let named = Path::new(&used).join(name);
                if folder.join(&named).is_file() {
                    let named = named.to_string_lossy().replace('\\', "/");
                    let named = named.trim_start_matches("./").to_owned();
                    found.manifests.push(named);
                }
            }
            let module = read(&target.join("go.mod")).unwrap_or_default();
            found.replaced.extend(replaced_below(&target, &module));
            let name = detect::go_directives(&module, "module").into_iter().next();
            if let Some(name) = name {
                modules.add(&name, target);
            }
        }
        found.replaced.extend(replaced_below(folder, &text));
        found.modules = Arc::new(modules);
        found
    }
}

fn has_dependencies_of_python(table: &toml::Table) -> bool {
    let project = table.get("project").and_then(toml::Value::as_table);
    project.is_some_and(|project| !detect::python_deps(project, table, None).is_empty())
}

fn sources_of_uv(table: &toml::Table) -> Option<&toml::Table> {
    table.get("tool")?.get("uv")?.get("sources")?.as_table()
}

fn may_be_artifact(wanted: &str, artifact: &str) -> bool {
    wanted == artifact
        || wanted.split_once("${").is_some_and(|(start, rest)| {
            let end = rest.rsplit_once('}').map_or("", |(_, end)| end);
            let inner = artifact.strip_prefix(start);
            inner.is_some_and(|inner| inner.ends_with(end))
        })
}

fn names_in(value: &toml::Value, found: &mut BTreeSet<String>) {
    match value {
        toml::Value::String(text) => found.extend(detect::requirement_name(text)),
        toml::Value::Array(values) => values.iter().for_each(|value| names_in(value, found)),
        toml::Value::Table(values) => values.values().for_each(|value| names_in(value, found)),
        _ => {}
    }
}

impl Reader<'_> {
    pub(super) fn folders_above(&self) -> Vec<PathBuf> {
        let Some(top) = self.top.as_deref() else {
            return Vec::new();
        };
        let above = self.dir.ancestors().skip(1);
        above
            .take_while(|folder| folder.starts_with(top))
            .map(Path::to_path_buf)
            .collect()
    }

    fn texts_of(&self, wanted: fn(Format) -> bool) -> Vec<&(PathBuf, String)> {
        let is_one = |(path, _): &&(PathBuf, String)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            manifests::format_of(&name).is_some_and(wanted)
        };
        self.texts.iter().filter(is_one).collect()
    }

    fn speaks(&self, wanted: fn(Format) -> bool) -> bool {
        self.texts.iter().any(|(path, _)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            manifests::format_of(&name)
                .or_else(|| manifests::format_of_source(&name))
                .is_some_and(wanted)
        })
    }

    pub(super) fn own(&self, name: &str) -> Option<&str> {
        let path = self.dir.join(name);
        let mut texts = self.texts.iter();
        let (_, text) = texts.find(|(known, _)| *known == path)?;
        Some(text)
    }

    pub(super) fn look_above(&mut self) {
        let above = self.folders_above();
        if !above.is_empty() {
            self.settings_above(&above);
            self.workspace_above(&above);
            if !self
                .texts_of(|format| matches!(format, Format::Node))
                .is_empty()
            {
                self.patches_above(&above);
                self.members_outside(&above);
            }
            if !self
                .texts_of(|format| matches!(format, Format::DotNet))
                .is_empty()
            {
                for folder in &above {
                    self.files_in(folder, &OF_DOT_NET);
                }
            }
            self.sources_of_python_above(&above);
            self.dart_above(&above);
            self.gradle_above(&above);
            self.maven_above(&above);
            self.scripts_above(&above);
            self.gems_above(&above);
            self.module_above(&above);
        }
        self.crates_above(&above);
        self.modules_of_go(&above);
    }

    pub(super) fn solution_of_dot_net(&self) -> Option<String> {
        if self
            .texts_of(|format| matches!(format, Format::DotNet))
            .is_empty()
        {
            return None;
        }
        let holds_one = |folder: &&Path| {
            rasp_write::folder_if_allowed(folder)
                .iter()
                .any(|entry| is_a_solution(&entry.path()))
        };
        let above = self.folders_above();
        let mut folders =
            std::iter::once(self.dir.as_path()).chain(above.iter().map(PathBuf::as_path));
        let found = folders.find(holds_one).map(Path::to_path_buf).or_else(|| {
            let mut texts = self.texts.iter().map(|(path, _)| path);
            let inner = texts.find(|path| is_a_solution(path))?;
            inner.parent().map(Path::to_path_buf)
        })?;
        Some(format!("{}/", found.to_string_lossy().replace('\\', "/")))
    }

    fn files_in(&mut self, folder: &Path, names: &[&str]) {
        for name in names {
            let path = folder.join(name);
            if let Some(path) = real(&path).filter(|path| path.is_file()) {
                self.also(&path);
            }
        }
    }

    fn settings_above(&mut self, above: &[PathBuf]) {
        let wanted: Vec<&str> = FOUND_BY_SEARCH
            .iter()
            .filter(|(is_one, _)| self.speaks(*is_one))
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        for folder in above {
            let names = self.known.settings_in(folder);
            let found = names.iter().filter(|name| {
                let mut wanted = wanted.iter();
                wanted.any(|wanted| is_named(wanted, name))
            });
            self.searched.extend(found.map(|name| folder.join(name)));
        }
    }

    fn scripts_above(&mut self, above: &[PathBuf]) {
        let names = Sources::Scripts.settings();
        let has_its_own = names.iter().any(|name| self.dir.join(name).is_file());
        if has_its_own || !self.speaks(|format| matches!(format, Format::Node | Format::TypeScript))
        {
            return;
        }
        let mut next = above.iter().find_map(|folder| {
            let mut paths = names.iter().map(|name| folder.join(name));
            paths.find(|path| path.is_file())
        });
        while let Some(path) = next.filter(|path| self.found.files.insert(path.clone())) {
            let settings = self.known.settings_of_scripts(&path);
            if !settings.aliases.targets.is_empty() {
                self.aliases.push(Arc::clone(&settings.aliases));
            }
            self.inherit(&path, &settings);
            let json = self.known.json(&path);
            let extends = json.as_ref().and_then(|json| json.get("extends")?.as_str());
            next = extends
                .filter(|extends| extends.starts_with('.'))
                .and_then(|extends| {
                    let folder = path.parent()?;
                    let names = [extends.to_owned(), format!("{extends}.json")];
                    let found = names.iter().filter_map(|name| real(&folder.join(name)));
                    found.into_iter().find(|path| path.is_file())
                });
        }
    }

    fn gems_above(&mut self, above: &[PathBuf]) {
        const LISTS: [&str; 2] = ["Gemfile", "gems.rb"];
        let has_a_list = |folder: &Path| LISTS.iter().any(|name| folder.join(name).is_file());
        let is_of_ruby = |path: &Path| {
            let end = path.extension();
            end.is_some_and(|end| end == "rb" || end == "gemspec")
        };
        if has_a_list(&self.dir) || !self.texts.iter().any(|(path, _)| is_of_ruby(path)) {
            return;
        }
        let Some(folder) = above.iter().find(|folder| has_a_list(folder)) else {
            return;
        };
        self.files_in(folder, &["Gemfile", "gems.rb"]);
        for name in ["Gemfile.lock", "gems.locked"] {
            let path = folder.join(name);
            if path.is_file() {
                _ = self.found.files.insert(path);
            }
        }
        let names_its_gems = LISTS
            .iter()
            .filter_map(|name| self.known.text(&folder.join(name)))
            .any(|text| {
                text.lines()
                    .any(|line| line.trim_start().starts_with("gemspec"))
            });
        if !names_its_gems {
            return;
        }
        let known = self.known.gems_in(folder);
        let own = self.texts.iter().filter(|(path, _)| is_of_ruby(path));
        let mut left: Vec<String> = own.flat_map(|(_, text)| gems_wanted_by(text)).collect();
        let mut seen = BTreeSet::new();
        while let Some(name) = left.pop() {
            let Some(gem) = known.get(&name).filter(|_| seen.insert(name.clone())) else {
                continue;
            };
            self.place(gem);
            let text = self.known.text(&gem.join(format!("{name}.gemspec")));
            left.extend(gems_wanted_by(text.as_deref().unwrap_or_default()));
        }
    }

    fn module_above(&mut self, above: &[PathBuf]) {
        let is_of_go =
            |(path, _): &(PathBuf, String)| path.extension().is_some_and(|end| end == "go");
        if !self.texts.iter().any(is_of_go) {
            return;
        }
        let root = above.iter().find(|folder| folder.join("go.mod").is_file());
        let Some(root) = root.and_then(|root| real(root)) else {
            return;
        };
        self.files_in(&root, &["go.mod"]);
        let sums = root.join("go.sum");
        if sums.is_file() {
            _ = self.found.files.insert(sums);
        }
        self.place(&root.join("vendor"));
        let text = self.known.text(&root.join("go.mod")).unwrap_or_default();
        let Some(module) = detect::go_directives(&text, "module").into_iter().next() else {
            return;
        };
        let below = |name: &String| {
            let rest = name.strip_prefix(module.as_str())?;
            let is_whole = rest.is_empty() || rest.starts_with('/');
            is_whole.then(|| root.join(rest.trim_start_matches('/')))
        };
        let names = self.known.names_in(&self.dir);
        let mut left: Vec<PathBuf> = names.of_kind(Sources::Go).filter_map(below).collect();
        let mut seen = BTreeSet::new();
        while let Some(folder) = left.pop() {
            let folder = real(&folder).filter(|path| path.is_dir());
            let Some(folder) = folder.filter(|path| !path.starts_with(&self.dir)) else {
                continue;
            };
            if !folder.starts_with(&root) || !seen.insert(folder.clone()) {
                continue;
            }
            let package = self.known.package_of_go(&folder, &module);
            left.extend(package.imports.iter().filter_map(below));
            let others = match self.dir.strip_prefix(&folder) {
                _ if !package.needs_its_folders => vec!["!*/**".to_owned()],
                Ok(own) => vec![without(own)],
                Err(_) => Vec::new(),
            };
            let place = Place::new(folder, others, Why::Named);
            _ = self.found.places.insert(place);
        }
    }

    fn workspace_above(&mut self, above: &[PathBuf]) {
        if detect::declares(&self.dir) {
            return;
        }
        for folder in above {
            if self.workspace.as_deref() == Some(folder) {
                return;
            }
            let Some(loaded) = self.known.workspace_at(folder) else {
                let is_one = ["lerna.json", "rush.json"]
                    .iter()
                    .any(|name| folder.join(name).is_file());
                if is_one && self.members_by_hand(folder) {
                    let files = SETTINGS_OF_RUSH.iter().map(|name| folder.join(name));
                    self.found.files.extend(files.filter(|path| path.is_file()));
                    return;
                }
                continue;
            };
            match &*loaded {
                Ok(workspace) => self.members(workspace),
                Err(_) if self.members_by_hand(folder) => {}
                Err(_) => {
                    let files = workspaces::global_files(folder).into_iter();
                    self.found.files.extend(files.map(|(_, path)| path));
                }
            }
            return;
        }
    }

    fn members(&mut self, members: &Members) {
        let mut own = members.owners_of(&self.dir);
        if own.is_empty() {
            own = self.needed_from_above(members);
            let folders = own.iter().filter_map(|index| {
                let package = members.workspace.packages.get(*index)?;
                Some(members.workspace.abs(package))
            });
            folders.for_each(|folder| self.place(&folder));
        }
        if own.is_empty() {
            return;
        }
        for upstream in members.with_what_they_need(&own) {
            self.upstream(&upstream);
        }
        let files = members.global_files.iter().cloned();
        self.found.files.extend(files);
    }

    fn needed_from_above(&self, members: &Members) -> BTreeSet<usize> {
        let locks = [
            "package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "bun.lock",
        ];
        let is_apart = locks.iter().any(|name| self.dir.join(name).is_file());
        let own = self.texts_of(|format| matches!(format, Format::Node));
        let own = own.into_iter().filter(|_| !is_apart);
        own.filter_map(|(_, text)| crate::lenient_json::parse(text))
            .flat_map(|json| keys_of(&json, &PARTS_OF_NODE))
            .filter_map(|name| members.names.get(&name).copied())
            .collect()
    }

    fn file_of_a_package_above(&self, name: &str, path: &str) -> Option<PathBuf> {
        let folder = self.folders_above().into_iter().find(|folder| {
            let json = self.known.json(&folder.join("package.json"));
            json.is_some_and(|json| json.get("name").and_then(Json::as_str) == Some(name))
        })?;
        let rest = path.strip_prefix(name)?.trim_start_matches('/');
        let json = self.known.json(&folder.join("package.json"))?;
        let exported = json.get("exports");
        let exported = exported.and_then(|all| all.get(format!("./{rest}"))?.as_str());
        let names = [
            exported.unwrap_or(rest).to_owned(),
            format!("{rest}.json"),
            format!("{rest}/tsconfig.json"),
        ];
        let mut paths = names.iter().filter(|name| !name.is_empty());
        paths.find_map(|name| real(&folder.join(name)).filter(|path| path.is_file()))
    }

    pub(super) fn packages_extended<'p>(&mut self, paths: impl Iterator<Item = &'p str>) {
        for path in paths {
            let parts = if path.starts_with('@') { 2 } else { 1 };
            let name = path.split('/').take(parts).collect::<Vec<_>>().join("/");
            let found = self.folders_above().into_iter().find_map(|folder| {
                let loaded = self.known.workspace_at(&folder)?;
                let members = loaded.as_ref().as_ref().ok()?;
                let index = members.names.get(&name)?;
                let package = members.workspace.packages.get(*index)?;
                Some(members.workspace.abs(package))
            });
            if let Some(folder) = found {
                self.place(&folder);
            } else if let Some(file) = self.file_of_a_package_above(&name, path) {
                self.also(&file);
            }
        }
    }

    fn patches_above(&mut self, above: &[PathBuf]) {
        let own = self.texts_of(|format| matches!(format, Format::Node));
        let needs: BTreeSet<String> = own
            .iter()
            .filter_map(|(_, text)| crate::lenient_json::parse(text))
            .flat_map(|json| keys_of(&json, &PARTS_OF_NODE))
            .collect();
        let needs_any = !needs.is_empty();
        for folder in above {
            let path = folder.join("package.json");
            let of_pnpm = folder.join("pnpm-workspace.yaml");
            let is_of_pnpm = of_pnpm.is_file();
            if let Some(json) = self.known.json(&path) {
                self.mentioned(&path, |found| {
                    manifests::node_for_all(&json, needs_any, found);
                    if !is_of_pnpm {
                        manifests::node_for_users(&json, &needs, found);
                    }
                });
                if let Some(patches) = read(&path).and_then(|text| manifests::patch_folder(&text)) {
                    self.mentioned(&path, |found| found.sure(&patches));
                }
            }
            if let Some(text) = read(&of_pnpm) {
                self.mentioned(&of_pnpm, |found| {
                    manifests::pnpm_for_all(&text, needs_any, found);
                });
            }
        }
    }

    fn members_by_hand(&mut self, folder: &Path) -> bool {
        let members = manifests::members_of_node(folder);
        if members.is_empty() {
            return false;
        }
        let paths = members
            .iter()
            .flat_map(|pattern| expanded(folder, pattern))
            .collect();
        self.needed_of(paths);
        for (_, path) in workspaces::global_files(folder) {
            _ = self.found.files.insert(path);
        }
        true
    }

    fn members_outside(&mut self, above: &[PathBuf]) {
        let mut paths = Vec::new();
        for folder in above {
            let members = manifests::members_of_node(folder);
            let is_out = |pattern: &&String| pattern.split('/').any(|part| part == "..");
            paths.extend(
                members
                    .iter()
                    .filter(is_out)
                    .flat_map(|pattern| expanded(folder, pattern)),
            );
        }
        self.needed_of(paths);
    }

    fn needed_of(&mut self, paths: Vec<PathBuf>) {
        let needs = |json: &Json| keys_of(json, &PARTS_OF_NODE);
        let mut known: BTreeMap<String, (PathBuf, Vec<String>)> = BTreeMap::new();
        for path in paths {
            let Some(text) = read(&path.join("package.json")) else {
                continue;
            };
            let json = crate::lenient_json::parse(&text);
            let name = json.as_ref().and_then(|json| json.get("name")?.as_str());
            match (&json, name) {
                (Some(json), Some(name)) => {
                    drop(known.insert(name.to_owned(), (path, needs(json))));
                }
                _ => self.place(&path),
            }
        }
        if known.is_empty() {
            return;
        }
        let own = self.texts_of(|format| matches!(format, Format::Node));
        let mut left: Vec<String> = own
            .iter()
            .filter_map(|(_, text)| crate::lenient_json::parse(text))
            .flat_map(|json| needs(&json))
            .collect();
        while let Some(name) = left.pop() {
            if let Some((path, needs)) = known.remove(&name) {
                left.extend(needs);
                self.place(&path);
            }
        }
    }

    fn crates_above(&mut self, above: &[PathBuf]) {
        let own = self.texts_of(|format| matches!(format, Format::Cargo));
        let tables: Vec<(PathBuf, toml::Table)> = own
            .into_iter()
            .filter_map(|(path, text)| Some((path.parent()?.to_path_buf(), text.parse().ok()?)))
            .collect();
        if tables.is_empty() {
            return;
        }
        self.settings_of_rust_above(above);
        let is_patched = self.known.takes_crates_from_elsewhere(&tables);
        for folder in above {
            for name in [".cargo/config.toml", ".cargo/config"] {
                if let Some(path) = real(&folder.join(name)).filter(|path| path.is_file()) {
                    _ = self.found.files.insert(path);
                }
                self.named_by_cargo(folder, name);
                if is_patched && let Some(config) = self.known.toml(&folder.join(name)) {
                    let path = folder.join("Cargo.toml");
                    self.mentioned(&path, |found| {
                        manifests::patched(&config, found);
                        manifests::vendored(&config, found);
                    });
                }
            }
        }
        let own = self
            .own("Cargo.toml")
            .and_then(|text| text.parse::<toml::Table>().ok())
            .unwrap_or_default();
        if own.contains_key("workspace") {
            return;
        }
        let named = own
            .get("package")
            .and_then(|package| package.get("workspace")?.as_str())
            .and_then(|named| real(&self.dir.join(named)));
        let folders = self.dir.ancestors().skip(1).map(Path::to_path_buf);
        let root = named.into_iter().chain(folders).find_map(|folder| {
            let path = folder.join("Cargo.toml");
            let table = self.known.toml(&path)?;
            table.contains_key("workspace").then_some((path, table))
        });
        let Some((path, root)) = root else {
            return;
        };
        let mut shared = BTreeSet::new();
        for (_, table) in &tables {
            shared_crates(table, &mut shared);
        }
        let known = root
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies"));
        let paths: Vec<&str> = shared
            .iter()
            .filter_map(|name| known?.get(name)?.get("path")?.as_str())
            .collect();
        self.mentioned(&path, |found| {
            for path in paths {
                found.sure(path);
            }
            if is_patched {
                manifests::patched(&root, found);
            }
        });
        let folder = path.parent().map_or_default(Path::to_path_buf);
        for name in ["Cargo.toml", "Cargo.lock"] {
            let path = folder.join(name);
            if path.is_file() {
                _ = self.found.files.insert(path);
            }
        }
        let manifests = self.known.manifests_of_crates(&folder, &root);
        self.list(folder, manifests.to_vec());
    }

    fn named_by_cargo(&mut self, folder: &Path, name: &str) {
        fn words(value: &toml::Value, found: &mut BTreeSet<String>) {
            match value {
                toml::Value::String(text) => {
                    let all = text.split([' ', '=']).filter(|word| !word.is_empty());
                    found.extend(all.map(str::to_owned));
                }
                toml::Value::Array(all) => all.iter().for_each(|value| words(value, found)),
                toml::Value::Table(all) => all.iter().for_each(|(_, value)| words(value, found)),
                _ => {}
            }
        }
        let mut left = vec![folder.join(name)];
        let mut seen = BTreeSet::new();
        while let Some(path) = left.pop().filter(|path| seen.insert(path.clone())) {
            let Some(config) = self.known.toml(&path) else {
                continue;
            };
            let mut all = BTreeSet::new();
            config.iter().for_each(|(_, value)| words(value, &mut all));
            let included = all.iter().map(|word| folder.join(".cargo").join(word));
            let included: Vec<PathBuf> = included.filter(|path| path.is_file()).collect();
            let named = all.iter().filter(|word| !Path::new(word).is_absolute());
            let named = named.map(|word| folder.join(word));
            let named = named.filter(|path| path.is_file() && !path.starts_with(&self.dir));
            self.found.files.extend(named);
            self.found.files.extend(included.iter().cloned());
            left.extend(included);
        }
    }

    fn list(&mut self, folder: PathBuf, files: Vec<String>) {
        if !files.is_empty() {
            _ = self.found.places.insert(Place::list(folder, files));
        }
    }

    fn settings_of_rust_above(&mut self, above: &[PathBuf]) {
        for names in SETTINGS_OF_RUST {
            let in_folder = |folder: &PathBuf| {
                let mut paths = names.iter().map(|name| folder.join(name));
                paths.find(|path| path.is_file())
            };
            if in_folder(&self.dir).is_none() {
                self.found.files.extend(above.iter().find_map(in_folder));
            }
        }
    }

    fn sources_of_python_above(&mut self, above: &[PathBuf]) {
        let own = self.texts_of(|format| matches!(format, Format::Python));
        let mut wanted = BTreeSet::new();
        let mut has_any = false;
        for (_, text) in own {
            if let Ok(table) = text.parse::<toml::Table>() {
                has_any |= has_dependencies_of_python(&table);
                let mut names = BTreeSet::new();
                let own = sources_of_uv(&table)
                    .into_iter()
                    .flatten()
                    .filter(|(_, source)| source.get("workspace").is_none())
                    .map(|(name, _)| name);
                let itself = table.get("project").and_then(|project| project.get("name"));
                let itself = itself.and_then(toml::Value::as_str);
                let own: BTreeSet<String> = own
                    .map(String::as_str)
                    .chain(itself)
                    .map(detect::pep503)
                    .collect();
                names_in(&toml::Value::Table(table), &mut names);
                wanted.extend(names.into_iter().filter(|name| !own.contains(name)));
            }
        }
        if wanted.is_empty() {
            return;
        }
        for folder in above {
            let path = folder.join("pyproject.toml");
            let table = self.known.toml(&path);
            let uv = table
                .as_ref()
                .and_then(|table| table.get("tool")?.get("uv"));
            let Some(uv) = uv.filter(|uv| uv.get("workspace").is_some()) else {
                continue;
            };
            let overridden = uv.get("override-dependencies").filter(|_| has_any);
            if let Some(overridden) = overridden {
                names_in(overridden, &mut wanted);
            }
            let members = uv
                .get("workspace")
                .and_then(|all| all.get("members")?.as_array());
            for member in members
                .into_iter()
                .flatten()
                .filter_map(toml::Value::as_str)
            {
                self.mentioned(&path, |found| found.seen(member));
            }
            let sources = uv.get("sources").and_then(toml::Value::as_table);
            let sources = sources.into_iter().flatten();
            let sources = sources.filter(|(name, _)| wanted.contains(&detect::pep503(name)));
            for (name, source) in sources {
                self.mentioned(&path, |found| manifests::toml_path(name, source, found));
            }
            return;
        }
    }

    fn modules_of_go(&mut self, above: &[PathBuf]) {
        let own: Vec<(PathBuf, String)> = self
            .texts_of(|format| matches!(format, Format::Go))
            .into_iter()
            .cloned()
            .collect();
        if own.is_empty() {
            return;
        }
        let path = std::iter::once(&self.dir)
            .chain(above)
            .map(|folder| folder.join("go.work"))
            .find(|path| path.is_file());
        if let Some(path) = path
            .as_ref()
            .filter(|path| path.parent() != Some(&self.dir))
        {
            let folder = path.parent().map_or_default(Path::to_path_buf);
            self.files_in(&folder, &["go.work", "go.work.sum"]);
            let workspace = self.known.workspace_of_go(path);
            self.list(folder.clone(), workspace.manifests.clone());
            self.place(&folder.join("vendor"));
        }
        let workspace = path
            .as_ref()
            .map_or_default(|path| self.known.workspace_of_go(path));
        self.follow_replaced(&own, &workspace.replaced);
        if !workspace.modules.targets.is_empty() {
            self.aliases.push(Arc::clone(&workspace.modules));
        }
    }

    fn follow_replaced(
        &mut self,
        own: &[(PathBuf, String)],
        by_the_workspace: &BTreeMap<String, PathBuf>,
    ) {
        let mut replaced = BTreeMap::new();
        let mut left = Vec::new();
        for (path, text) in own {
            let of_this = replaced_below(path.parent().unwrap_or(path), text);
            replaced.extend(of_this.map(|(module, target)| (module, (path, target))));
            left.extend(detect::go_directives(text, "require"));
            if !manifests::lists_all_modules(text) {
                left.extend(replaced.keys().cloned());
            }
        }
        let mut seen = BTreeSet::new();
        while let Some(module) = left.pop() {
            if !seen.insert(module.clone()) {
                continue;
            }
            let (manifest, target) = match by_the_workspace.get(&module) {
                Some(target) => (None, target.clone()),
                None => match replaced.get(&module) {
                    Some((manifest, target)) => (Some(*manifest), target.clone()),
                    None => continue,
                },
            };
            let manifest = manifest.map_or_else(|| self.dir.join("go.mod"), PathBuf::clone);
            self.mentioned(&manifest, |found| found.sure(&target.to_string_lossy()));
            let text = read(&target.join("go.mod")).unwrap_or_default();
            left.extend(detect::go_directives(&text, "require"));
        }
    }

    fn dart_above(&mut self, above: &[PathBuf]) {
        let is_shared = |text: &str| text.contains("resolution:") && text.contains("workspace");
        let own = self.texts_of(|format| matches!(format, Format::Dart));
        let own: Vec<String> = own
            .into_iter()
            .filter(|(_, text)| is_shared(text))
            .map(|(_, text)| text.clone())
            .collect();
        if own.is_empty() {
            return;
        }
        let root = above.iter().find_map(|folder| {
            let path = folder.join("pubspec.yaml");
            let yaml: serde_yaml_ng::Value = serde_yaml_ng::from_str(&read(&path)?).ok()?;
            let members = yaml.get("workspace")?.as_sequence()?;
            let members = members.iter().filter_map(|member| member.as_str());
            let members: Vec<PathBuf> = members
                .flat_map(|member| expanded(folder, member))
                .collect();
            Some((folder.clone(), members, yaml))
        });
        let Some((folder, members, root)) = root else {
            return;
        };
        self.files_in(
            &folder,
            &["pubspec.yaml", "pubspec.lock", "pubspec_overrides.yaml"],
        );
        let parsed = |text: &str| serde_yaml_ng::from_str::<serde_yaml_ng::Value>(text).ok();
        let names = |yaml: &serde_yaml_ng::Value| -> Vec<String> {
            ["dependencies", "dev_dependencies", "dependency_overrides"]
                .iter()
                .filter_map(|part| yaml.get(part)?.as_mapping())
                .flat_map(|all| all.keys().filter_map(|key| key.as_str()))
                .map(str::to_owned)
                .collect()
        };
        let mut wanted: BTreeSet<String> = own
            .iter()
            .filter_map(|text| parsed(text))
            .flat_map(|yaml| names(&yaml))
            .collect();
        wanted.extend(names(&root));
        for member in members {
            let text = read(&member.join("pubspec.yaml")).unwrap_or_default();
            let name = parsed(&text).and_then(|yaml| Some(yaml.get("name")?.as_str()?.to_owned()));
            if name.is_some_and(|name| wanted.contains(&name)) {
                self.place(&member);
            }
        }
    }

    fn place(&mut self, folder: &Path) {
        if let Some(dir) = real(folder)
            && !dir.starts_with(&self.dir)
            && !self.dir.starts_with(&dir)
            && !is_of_the_system(&dir)
            && self.is_near(&dir)
        {
            _ = self
                .found
                .places
                .insert(Place::new(dir, Vec::new(), Why::Named));
        }
    }

    fn gradle_above(&mut self, above: &[PathBuf]) {
        let is_settings = |path: &Path| {
            let name = path.file_name().unwrap_or_default();
            name == "settings.gradle" || name == "settings.gradle.kts"
        };
        let is_gradle = |path: &Path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".gradle") || name.ends_with(".gradle.kts")
        };
        let own: Vec<&(PathBuf, String)> = self
            .texts
            .iter()
            .filter(|(path, _)| is_gradle(path))
            .collect();
        let is_a_root = own
            .iter()
            .any(|(path, _)| is_settings(path) && path.parent() == Some(&self.dir));
        if own.is_empty() || is_a_root {
            return;
        }
        let mut build: String = own.into_iter().map(|(_, text)| text.as_str()).collect();
        let settings = above.iter().find_map(|folder| {
            ["settings.gradle.kts", "settings.gradle"]
                .iter()
                .map(|name| folder.join(name))
                .find(|path| path.is_file())
        });
        let Some((settings, text)) = settings.and_then(|path| Some((path.clone(), read(&path)?)))
        else {
            return;
        };
        let folder = settings.parent().map_or_default(Path::to_path_buf);
        for name in OF_GRADLE {
            let path = folder.join(name);
            if path.is_file() {
                _ = self.found.files.insert(path);
            } else if path.is_dir() {
                self.place(&path);
            }
        }
        self.place(&folder.join("buildSrc"));
        let included: String = text
            .lines()
            .filter(|line| line.contains("includeBuild"))
            .flat_map(|line| [line, "\n"])
            .collect();
        if let Some(format) = manifests::format_of("settings.gradle") {
            let doubt = self.found.doubt.take();
            self.mentioned(&settings, |found| manifests::read(format, &included, found));
            self.found.doubt = doubt;
        }
        let between = above.iter().take_while(|at| at.starts_with(&folder));
        for folder in between {
            for name in ["build.gradle.kts", "build.gradle"] {
                let path = folder.join(name);
                if let Some(shared) = self.known.text(&path) {
                    build.push_str(&for_subprojects(&shared));
                    _ = self.found.files.insert(path);
                }
            }
        }
        for name in ["checkstyle", "codenarc", "detekt", "pmd", "spotbugs"] {
            let path = folder.join("config").join(name);
            if path.is_dir() {
                self.place(&path);
            }
        }
        let mut plugins = self.known.plugins_of_gradle(&folder, &text).to_vec();
        loop {
            let used = plugins.extract_if(.., |(name, _)| build.contains(name.as_str()));
            let more: String = used.map(|(_, text)| text + "\n").collect();
            if more.is_empty() {
                break;
            }
            if let Some(format) = manifests::format_of("build.gradle") {
                let doubt = self.found.doubt.take();
                self.mentioned(&settings, |found| {
                    found.is_outside = true;
                    manifests::read(format, &more, found);
                });
                self.found.doubt = doubt;
            }
            build.push_str(&more);
        }
        for (name, path) in projects_of_gradle(&text, &folder) {
            let accessor: Vec<String> = name.split(':').map(camel).collect();
            let is_used = [
                format!("\":{name}\""),
                format!("':{name}'"),
                format!("projects.{}", accessor.join(".")),
            ]
            .iter()
            .any(|sign| build.contains(sign));
            if is_used {
                self.place(&path);
            }
        }
    }

    fn maven_above(&mut self, above: &[PathBuf]) {
        let is_one = self.speaks(|format| matches!(format, Format::Maven));
        let has_its_own = self.dir.join(".mvn").is_dir();
        if let Some(folder) = above.iter().find(|folder| folder.join(".mvn").is_dir())
            && is_one
            && !has_its_own
        {
            self.place(&folder.join(".mvn"));
        }
    }

    fn project_at(path: &Path) -> Option<(PathBuf, Project)> {
        let path = if path.is_dir() {
            path.join("pom.xml")
        } else {
            path.to_path_buf()
        };
        let path = real(&path)?;
        let project = manifests::project_of_maven(&read(&path)?);
        Some((path, project))
    }

    pub(super) fn follow_maven(&mut self) {
        if self.wanted_of_maven.is_empty() {
            return;
        }
        let mut left: Vec<PathBuf> = self
            .read
            .iter()
            .filter(|path| path.file_name() == Some(OsStr::new("pom.xml")))
            .filter(|path| !path.starts_with(&self.dir))
            .cloned()
            .collect();
        left.extend(
            self.folders_above()
                .into_iter()
                .map(|folder| folder.join("pom.xml")),
        );
        let mut seen = BTreeSet::new();
        while let Some(path) = left.pop() {
            let Some((path, project)) = Self::project_at(&path) else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            let folder = path.parent().map_or_default(Path::to_path_buf);
            left.extend(project.modules.iter().map(|module| folder.join(module)));
            let mut wanted = self.wanted_of_maven.iter();
            if wanted.any(|wanted| may_be_artifact(wanted, &project.artifact)) {
                self.place(&folder);
            }
        }
    }

    pub(super) fn follow_composer(&mut self, manifest: &Path, folder: &Path, urls: &[String]) {
        if urls.is_empty() {
            return;
        }
        let parts = ["require", "require-dev"];
        let wanted = |path: &Path| {
            let json = crate::lenient_json::parse(&read(path)?)?;
            let name = json.get("name").and_then(Json::as_str).unwrap_or_default();
            Some((name.to_owned(), keys_of(&json, &parts)))
        };
        let mut known: BTreeMap<String, (PathBuf, Vec<String>)> = BTreeMap::new();
        for path in urls.iter().flat_map(|url| expanded(folder, url)) {
            match wanted(&path.join("composer.json")) {
                Some((name, needs)) => drop(known.insert(name, (path, needs))),
                None if holds_a_package(&path) => self.place(&path),
                None => {}
            }
        }
        let mut left = wanted(manifest).map_or_default(|(_, needs)| needs);
        while let Some(name) = left.pop() {
            if let Some((path, needs)) = known.remove(&name) {
                left.extend(needs);
                self.place(&path);
            }
        }
    }
}
