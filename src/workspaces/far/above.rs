use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as Json;

use super::code;
use super::manifests::PARTS_OF_NODE;
use super::manifests::{self, Format, Project};
use super::{
    Aliases, Known, Members, Reader, Sources, holds_a_package, is_of_the_system, read, real,
};
use crate::workspaces::{self, detect};

const OF_RUST: [&str; 6] = [
    "rust-toolchain",
    "rust-toolchain.toml",
    "clippy.toml",
    ".clippy.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
];

const OF_DOT_NET: [&str; 10] = [
    ".editorconfig",
    ".globalconfig",
    "Directory.Build.props",
    "Directory.Build.targets",
    "Directory.Packages.props",
    "Directory.Build.rsp",
    "global.json",
    "NuGet.Config",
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

const OF_GRADLE: [&str; 6] = [
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
    "gradle.properties",
    "gradle",
];

const SETTINGS_OF_GRADLE: [&str; 2] = ["settings.gradle.kts", "settings.gradle"];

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

const BLOCKS_FOR_OTHERS: [&str; 3] = ["allprojects", "configure", "subprojects"];

fn blocks_of_gradle(text: &str, own: &str) -> String {
    let own = [format!("project(\":{own}\")"), format!("project(':{own}')")];
    let words = BLOCKS_FOR_OTHERS.into_iter();
    let mut found = String::new();
    for word in words.chain(own.iter().map(String::as_str)) {
        let mut end = 0;
        for (at, _) in text.match_indices(word) {
            if at < end {
                continue;
            }
            let rest = text.get(at..).unwrap_or_default();
            let Some((head, inner)) = rest.split_once('{') else {
                continue;
            };
            if !head.contains(['\n', ';', '}']) {
                let (block, rest) = code::closed(inner, '{', '}');
                end = text.len() - rest.len();
                found.push_str(block);
                found.push('\n');
            }
        }
    }
    found
}

fn projects_of_gradle(settings: &str, folder: &Path) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    for line in settings.lines() {
        let named = strings(line);
        if line.contains("projectDir") {
            if let [project, .., path] = named.as_slice() {
                let name = project.trim_start_matches(':').to_owned();
                drop(found.insert(name, folder.join(path.trim_start_matches("$rootDir/"))));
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

pub(crate) fn expanded(folder: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut found = vec![folder.to_path_buf()];
    for part in pattern.split('/').filter(|part| !matches!(*part, "" | ".")) {
        if part == "**" {
            let mut left = found.clone();
            while let Some(folder) = left.pop() {
                let inner = rasp_write::folder_if_allowed(&folder).into_iter();
                let inner: Vec<PathBuf> = inner
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .filter(|entry| {
                        let name = entry.file_name();
                        name != "node_modules" && !name.as_encoded_bytes().starts_with(b".")
                    })
                    .map(|entry| entry.path())
                    .filter(|folder| !folder.join("CACHEDIR.TAG").is_file())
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
    fn expanded(&self, folder: &Path, pattern: &str) -> Arc<[PathBuf]> {
        let key = (folder.to_path_buf(), pattern.to_owned());
        if let Some(known) = self.memory(|memory| memory.expanded.get(&key).cloned()) {
            return known;
        }
        let found: Arc<[PathBuf]> = expanded(folder, pattern).into();
        drop(self.memory(|memory| memory.expanded.insert(key, Arc::clone(&found))));
        found
    }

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
            for next in paths.iter().filter_map(|path| self.real(path)) {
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
        let named = named.and_then(|named| self.real(&folder.join(named)));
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
pub(super) struct GoWorkspace {
    modules: Arc<Aliases>,
    replaced: BTreeMap<String, PathBuf>,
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

    fn own(&self, name: &str) -> Option<&str> {
        let path = self.dir.join(name);
        let mut texts = self.texts.iter();
        let (_, text) = texts.find(|(known, _)| *known == path)?;
        Some(text)
    }

    pub(super) fn look_above(&mut self) {
        let above = self.folders_above();
        if !above.is_empty() {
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
            if let Some(path) = self.known.real(&path).filter(|path| path.is_file()) {
                self.also(&path);
            }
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
        let own = members.owners_of(&self.dir);
        if own.is_empty() {
            return;
        }
        for upstream in members.with_what_they_need(&own) {
            self.upstream(&upstream);
        }
        let files = members.global_files.iter().cloned();
        self.found.files.extend(files);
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
                let text = self.known.text(&path);
                if let Some(patches) = text.and_then(|text| manifests::patch_folder(&text)) {
                    self.mentioned(&path, |found| found.sure(&patches));
                }
            }
            if let Some(text) = self.known.text(&of_pnpm) {
                self.mentioned(&of_pnpm, |found| {
                    manifests::pnpm_for_all(&text, needs_any, found);
                });
            }
        }
    }

    fn members_by_hand(&mut self, folder: &Path) -> bool {
        let members = self.known.members_of_node(folder);
        if members.is_empty() {
            return false;
        }
        self.keep_around(folder, &members, None);
        let paths = members
            .iter()
            .flat_map(|pattern| self.known.expanded(folder, pattern).to_vec())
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
            let members = self.known.members_of_node(folder);
            self.keep_around(folder, &members, None);
            let is_out = |pattern: &&String| pattern.split('/').any(|part| part == "..");
            paths.extend(
                members
                    .iter()
                    .filter(is_out)
                    .flat_map(|pattern| self.known.expanded(folder, pattern).to_vec()),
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
        let is_patched = self.known.takes_crates_from_elsewhere(&tables);
        for folder in above {
            self.files_in(folder, &OF_RUST);
            for name in [".cargo/config.toml", ".cargo/config"] {
                let path = self.known.real(&folder.join(name));
                if let Some(path) = path.filter(|path| path.is_file()) {
                    _ = self.found.files.insert(path);
                }
                if is_patched && let Some(config) = self.known.toml(&folder.join(name)) {
                    let path = folder.join("Cargo.toml");
                    self.mentioned(&path, |found| manifests::patched(&config, found));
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
            .and_then(|named| self.known.real(&self.dir.join(named)));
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
        }
        let workspace = path
            .as_ref()
            .map_or_default(|path| self.known.workspace_of_go(path));
        self.follow_replaced(&own, &workspace.replaced);
        if !workspace.modules.is_empty() {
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
                .flat_map(|member| self.known.expanded(folder, member).to_vec())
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
        if let Some(dir) = self.known.real(folder)
            && !dir.starts_with(&self.dir)
            && !self.dir.starts_with(&dir)
            && !is_of_the_system(&dir)
            && self.is_near(&dir)
        {
            let place = self.known.place(dir, Vec::new(), false);
            _ = self.found.places.insert(place);
        }
    }

    pub(super) fn package_above(&mut self, name: &str) {
        let above = self.folders_above();
        let mut above = above.iter();
        let loaded = above.find_map(|folder| self.known.workspace_at(folder));
        let found = loaded.and_then(|loaded| loaded.as_ref().as_ref().ok()?.named(name));
        if let Some(upstream) = found {
            self.upstream(&upstream);
        }
    }

    pub(super) fn root_of_gradle(&self, path: &Path, text: &str) -> Option<String> {
        let name = path.file_name()?.to_string_lossy();
        let is_gradle = name.ends_with(".gradle") || name.ends_with(".gradle.kts");
        let asks = || ["rootDir", "rootProject", "settingsDir"].iter();
        if !is_gradle || !asks().any(|word| text.contains(word)) {
            return None;
        }
        let folder = path.parent()?;
        let top = self.top.as_deref().unwrap_or(&self.dir);
        let mut above = folder.ancestors().take_while(|at| at.starts_with(top));
        let root = above.find(|at| {
            SETTINGS_OF_GRADLE
                .iter()
                .any(|name| at.join(name).is_file())
        })?;
        (root != folder).then(|| root.to_string_lossy().replace('\\', "/"))
    }

    fn gradle_above(&mut self, above: &[PathBuf]) {
        let is_settings = |path: &Path| {
            let name = path.file_name().unwrap_or_default();
            SETTINGS_OF_GRADLE.iter().any(|known| name == *known)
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
            SETTINGS_OF_GRADLE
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
        let projects = projects_of_gradle(&text, &folder);
        let is_own = |(_, path): &(&String, &PathBuf)| **path == self.dir;
        let own = projects.iter().find(is_own);
        let own = own.map_or("", |(name, _)| name).to_owned();
        for folder in above.iter().filter(|at| at.starts_with(&folder)) {
            for name in ["build.gradle", "build.gradle.kts"] {
                if let Some(text) = read(&folder.join(name)) {
                    build.push_str(&blocks_of_gradle(&text, &own));
                    _ = self.found.files.insert(folder.join(name));
                }
            }
        }
        for (name, path) in projects {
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
            if self.wanted_of_maven.contains(&project.artifact) {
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
        for path in urls
            .iter()
            .flat_map(|url| self.known.expanded(folder, url).to_vec())
        {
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
