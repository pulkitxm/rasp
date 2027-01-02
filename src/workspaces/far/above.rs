use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as Json;

use super::manifests::{self, Format, Project};
use super::{Alias, Place, Reader, Sources, holds_a_package, read, real};
use crate::workspaces::{self, Workspace, detect};

const OF_DOT_NET: [&str; 7] = [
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

const OF_GRADLE: [&str; 6] = [
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
    "gradle.properties",
    "gradle",
];

const PARTS_OF_NODE: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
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

fn expanded(folder: &Path, pattern: &str) -> Vec<PathBuf> {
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

fn is_from_elsewhere(manifest: &toml::Table, folders: &mut Vec<String>) -> bool {
    let mut is_one = false;
    for (name, value) in manifest {
        let Some(table) = value.as_table() else {
            continue;
        };
        if !name.ends_with("dependencies") {
            is_one |= name != "package" && is_from_elsewhere(table, folders);
            continue;
        }
        for wanted in table.values() {
            match wanted.get("path").and_then(toml::Value::as_str) {
                Some(path) => folders.push(path.to_owned()),
                None => is_one = true,
            }
        }
    }
    is_one
}

fn needs_crates_from_elsewhere(texts: &[(PathBuf, toml::Table)]) -> bool {
    let mut left = texts.to_vec();
    let mut seen: BTreeSet<PathBuf> = left.iter().map(|(folder, _)| folder.clone()).collect();
    while let Some((folder, table)) = left.pop() {
        let mut paths = Vec::new();
        if is_from_elsewhere(&table, &mut paths) {
            return true;
        }
        for next in paths.iter().filter_map(|path| real(&folder.join(path))) {
            let text = read(&next.join("Cargo.toml")).and_then(|text| text.parse().ok());
            if let Some(table) = text.filter(|_| seen.insert(next.clone())) {
                left.push((next, table));
            }
        }
    }
    false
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
    fn folders_above(&self) -> Vec<PathBuf> {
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
            self.crates_above(&above);
            self.sources_of_python_above(&above);
            self.dart_above(&above);
            self.gradle_above(&above);
        }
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

    fn load(&self, folder: &Path) -> Option<super::Loaded> {
        if let Some(known) = self
            .known
            .memory(|memory| memory.workspaces.get(folder).cloned())
        {
            return known;
        }
        let loaded = detect::declares(folder).then(|| {
            Arc::new(
                Workspace::rooted_at(folder.to_path_buf()).map_err(|error| format!("{error:#}")),
            )
        });
        drop(self.known.memory(|memory| {
            memory
                .workspaces
                .insert(folder.to_path_buf(), loaded.clone())
        }));
        loaded
    }

    fn workspace_above(&mut self, above: &[PathBuf]) {
        if detect::declares(&self.dir) {
            return;
        }
        for folder in above {
            if self.workspace.as_deref() == Some(folder) {
                return;
            }
            let Some(loaded) = self.load(folder) else {
                continue;
            };
            match &*loaded {
                Ok(workspace) => self.members(workspace),
                Err(_) if self.members_by_hand(folder) => {}
                Err(why) => {
                    _ = self.found.doubt.get_or_insert_with(|| {
                        format!("the workspace above it cannot be understood: {why}")
                    });
                }
            }
            return;
        }
    }

    fn members(&mut self, workspace: &Workspace) {
        let own: BTreeSet<usize> = workspace
            .packages
            .iter()
            .enumerate()
            .filter(|(_, package)| workspace.abs(package).starts_with(&self.dir))
            .map(|(index, _)| index)
            .collect();
        let own = if own.is_empty() {
            let relative = self.dir.strip_prefix(&workspace.root).unwrap_or(&self.dir);
            let relative = relative.to_string_lossy().replace('\\', "/");
            let owner = workspace.owner_of(&relative);
            owner
                .filter(|owner| {
                    let package = workspace.packages.get(*owner);
                    package.is_some_and(|package| package.path != ".")
                })
                .into_iter()
                .collect()
        } else {
            own
        };
        if own.is_empty() {
            return;
        }
        for upstream in workspace.folders_below(&own) {
            self.upstream(&upstream);
        }
        for (_, path) in workspaces::global_files(&workspace.root) {
            _ = self.found.files.insert(path);
        }
    }

    fn patches_above(&mut self, above: &[PathBuf]) {
        for folder in above {
            let path = folder.join("package.json");
            if let Some(text) = read(&path)
                && let Some(json) = crate::lenient_json::parse(&text)
            {
                self.mentioned(&path, |found| manifests::node_for_all(&json, found));
                if let Some(patches) = manifests::patch_folder(&text) {
                    self.mentioned(&path, |found| found.sure(&patches));
                }
            }
            let path = folder.join("pnpm-workspace.yaml");
            if let Some(text) = read(&path) {
                self.mentioned(&path, |found| manifests::pnpm_for_all(&text, found));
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
        let is_patched = needs_crates_from_elsewhere(&tables);
        for folder in above {
            self.files_in(folder, &[".cargo/config.toml", ".cargo/config"]);
            let config = read(&folder.join(".cargo/config.toml"));
            if let Some(config) = config.and_then(|text| text.parse::<toml::Table>().ok())
                && is_patched
            {
                let path = folder.join("Cargo.toml");
                self.mentioned(&path, |found| manifests::patched(&config, found));
            }
        }
        let root = above.iter().find_map(|folder| {
            let path = folder.join("Cargo.toml");
            let table: toml::Table = read(&path)?.parse().ok()?;
            table.contains_key("workspace").then_some((path, table))
        });
        let has_its_own = self
            .own("Cargo.toml")
            .and_then(|text| text.parse::<toml::Table>().ok())
            .is_some_and(|table| table.contains_key("workspace"));
        let Some((path, root)) = root.filter(|_| !has_its_own) else {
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
        for (_, text) in own {
            if let Ok(table) = text.parse::<toml::Table>() {
                names_in(&toml::Value::Table(table), &mut wanted);
            }
        }
        if wanted.is_empty() {
            return;
        }
        for folder in above {
            let path = folder.join("pyproject.toml");
            let table = read(&path).and_then(|text| text.parse::<toml::Table>().ok());
            let uv = table.and_then(|table| table.get("tool")?.get("uv").cloned());
            let Some(uv) = uv.filter(|uv| uv.get("workspace").is_some()) else {
                continue;
            };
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
        if self
            .texts_of(|format| matches!(format, Format::Go))
            .is_empty()
        {
            return;
        }
        let folders = std::iter::once(&self.dir).chain(above);
        let Some(path) = folders
            .map(|folder| folder.join("go.work"))
            .find(|path| path.is_file())
        else {
            return;
        };
        let Some(text) = read(&path) else {
            return;
        };
        let folder = path.parent().map_or_default(Path::to_path_buf);
        if folder != self.dir {
            self.files_in(&folder, &["go.work", "go.work.sum"]);
        }
        for used in manifests::used_by_go(&text) {
            let Some(target) = real(&folder.join(&used)) else {
                continue;
            };
            let module = read(&target.join("go.mod")).unwrap_or_default();
            if let Some(needle) = detect::go_directives(&module, "module").into_iter().next() {
                self.aliases.push(Alias {
                    needle,
                    target,
                    sources: Sources::Go,
                });
            }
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
        {
            _ = self.found.places.insert(Place::new(dir, Vec::new(), false));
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
        let build: String = own.into_iter().map(|(_, text)| text.as_str()).collect();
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
            self.mentioned(&settings, |found| manifests::read(format, &included, found));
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
