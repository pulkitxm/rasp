use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value as Json;

use super::manifests::{self, Format};
use super::once::{Group, Members, PARTS_OF_COMPOSER, PARTS_OF_NODE, Whole, needs_of};
use super::{Alias, Known, Place, Reader, Sources, read, real};
use crate::workspaces::{self, detect};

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

pub(super) fn is_a_solution(path: &Path) -> bool {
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

pub(super) fn keys_of(json: &Json, parts: &[&str]) -> Vec<String> {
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

fn needs_crates_from_elsewhere(known: &Known, texts: &[(PathBuf, Arc<toml::Table>)]) -> bool {
    let mut left = texts.to_vec();
    let mut seen: BTreeSet<PathBuf> = left.iter().map(|(folder, _)| folder.clone()).collect();
    while let Some((folder, table)) = left.pop() {
        let mut paths = Vec::new();
        if is_from_elsewhere(&table, &mut paths) {
            return true;
        }
        for next in paths.iter().filter_map(|path| real(&folder.join(path))) {
            let table = known.table(&next.join("Cargo.toml"));
            if let Some(table) = table.filter(|_| seen.insert(next.clone())) {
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
        let holds_one = |folder: &&Path| self.known.holds_a_solution(folder);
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

    fn workspace_above(&mut self, above: &[PathBuf]) {
        if self.known.declares(&self.dir) {
            return;
        }
        for folder in above {
            if self.workspace.as_deref() == Some(folder) {
                return;
            }
            if !self.known.declares(folder) {
                continue;
            }
            match self.known.whole(folder) {
                Some(whole) => self.members(&whole),
                None => self.members_by_hand(folder),
            }
            return;
        }
    }

    fn members(&mut self, whole: &Whole) {
        let inner = whole
            .at
            .range::<Path, _>((Bound::Included(self.dir.as_path()), Bound::Unbounded))
            .take_while(|(path, _)| path.starts_with(&self.dir));
        let mut own: Vec<usize> = inner.map(|(_, index)| *index).collect();
        if own.is_empty() {
            let owner = self.dir.ancestors().find_map(|folder| whole.at.get(folder));
            own.extend(owner.filter(|owner| {
                let package = whole.workspace.packages.get(**owner);
                package.is_some_and(|package| package.path != ".")
            }));
        }
        if own.is_empty() {
            return;
        }
        let mut seen: BTreeSet<usize> = own.iter().copied().collect();
        while let Some(index) = own.pop() {
            if let Some(upstream) = whole.folders.get(index) {
                self.upstream(upstream);
            }
            let package = whole.workspace.packages.get(index);
            for name in package
                .into_iter()
                .flat_map(|package| &package.dependencies)
            {
                own.extend(whole.names.get(name).filter(|next| seen.insert(**next)));
            }
        }
        self.found.files.extend(whole.shared.iter().cloned());
    }

    fn patches_above(&mut self, above: &[PathBuf]) {
        for folder in above {
            let path = folder.join("package.json");
            if let Some(text) = self.known.text(&path)
                && let Some(json) = crate::lenient_json::parse(&text)
            {
                self.mentioned(&path, |found| manifests::node_for_all(&json, found));
                if let Some(patches) = manifests::patch_folder(&text) {
                    self.mentioned(&path, |found| found.sure(&patches));
                }
            }
            let path = folder.join("pnpm-workspace.yaml");
            if let Some(text) = self.known.text(&path) {
                self.mentioned(&path, |found| manifests::pnpm_for_all(&text, found));
            }
        }
    }

    fn members_by_hand(&mut self, folder: &Path) {
        let members = self.known.members_of_node(folder, Group::Node);
        self.needed_of(&[members]);
        for (_, path) in workspaces::global_files(folder) {
            _ = self.found.files.insert(path);
        }
    }

    fn members_outside(&mut self, above: &[PathBuf]) {
        let of = |folder: &PathBuf| self.known.members_of_node(folder, Group::NodeOutside);
        let members: Vec<Arc<Members>> = above.iter().map(of).collect();
        self.needed_of(&members);
    }

    fn needed_of(&mut self, members: &[Arc<Members>]) {
        if members.iter().all(|members| members.known.is_empty()) {
            self.chosen(members, Vec::new());
            return;
        }
        let own = self.texts_of(|format| matches!(format, Format::Node));
        let needs = own
            .iter()
            .filter_map(|(_, text)| needs_of(text, &PARTS_OF_NODE))
            .flatten()
            .collect();
        self.chosen(members, needs);
    }

    fn chosen(&mut self, members: &[Arc<Members>], mut left: Vec<String>) {
        for path in members.iter().flat_map(|members| &members.nameless) {
            self.place(path);
        }
        let mut seen: BTreeSet<String> = left.iter().cloned().collect();
        while let Some(name) = left.pop() {
            for (path, needs) in members.iter().filter_map(|all| all.known.get(&name)) {
                left.extend(
                    needs
                        .iter()
                        .filter(|name| seen.insert((*name).clone()))
                        .cloned(),
                );
                self.place(path);
            }
        }
    }

    fn crates_above(&mut self, above: &[PathBuf]) {
        let own = self.texts_of(|format| matches!(format, Format::Cargo));
        let tables: Vec<(PathBuf, Arc<toml::Table>)> = own
            .into_iter()
            .filter_map(|(path, _)| Some((path.parent()?.to_path_buf(), self.known.table(path)?)))
            .collect();
        if tables.is_empty() {
            return;
        }
        let known = self.known;
        let is_patched = LazyCell::new(|| needs_crates_from_elsewhere(known, &tables));
        for folder in above {
            self.files_in(folder, &[".cargo/config.toml", ".cargo/config"]);
            if let Some(config) = known.table(&folder.join(".cargo/config.toml"))
                && *is_patched
            {
                let path = folder.join("Cargo.toml");
                self.mentioned(&path, |found| manifests::patched(&config, found));
            }
        }
        let root = above.iter().find_map(|folder| {
            let path = folder.join("Cargo.toml");
            let table = known.table(&path)?;
            table.contains_key("workspace").then_some((path, table))
        });
        let has_its_own = known
            .table(&self.dir.join("Cargo.toml"))
            .is_some_and(|table| table.contains_key("workspace"));
        let Some((path, root)) = root.filter(|_| !has_its_own) else {
            return;
        };
        let mut shared = BTreeSet::new();
        for (_, table) in &tables {
            shared_crates(table, &mut shared);
        }
        let shared_ones = root
            .get("workspace")
            .and_then(|workspace| workspace.get("dependencies"));
        let paths: Vec<&str> = shared
            .iter()
            .filter_map(|name| shared_ones?.get(name)?.get("path")?.as_str())
            .collect();
        self.mentioned(&path, |found| {
            for path in paths {
                found.sure(path);
            }
            if *is_patched {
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
        for (path, _) in own {
            let table = self.known.table(path);
            for value in table.iter().flat_map(|table| table.values()) {
                names_in(value, &mut wanted);
            }
        }
        if wanted.is_empty() {
            return;
        }
        for folder in above {
            let path = folder.join("pyproject.toml");
            let table = self.known.table(&path);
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
        let folder = path.parent().map_or_default(Path::to_path_buf);
        if folder != self.dir {
            self.files_in(&folder, &["go.work", "go.work.sum"]);
        }
        let modules = self.known.modules(&path, || {
            let text = read(&path).unwrap_or_default();
            let used = manifests::used_by_go(&text).into_iter().filter_map(|used| {
                let target = real(&folder.join(&used))?;
                let module = read(&target.join("go.mod")).unwrap_or_default();
                let needle = detect::go_directives(&module, "module")
                    .into_iter()
                    .next()?;
                Some(Alias {
                    needle,
                    target,
                    pattern: None,
                    sources: Sources::Go,
                })
            });
            used.collect()
        });
        self.aliases.push(modules);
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
            let text = self.known.text(&path)?;
            let yaml: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).ok()?;
            let members = yaml.get("workspace")?.as_sequence()?;
            let members = members.iter().filter_map(|member| member.as_str());
            let members: Vec<String> = members.map(str::to_owned).collect();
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
        let with_name = |member: PathBuf| {
            let text = read(&member.join("pubspec.yaml"))?;
            let name = parsed(&text)?.get("name")?.as_str()?.to_owned();
            Some((name, member))
        };
        let members = self.known.members_of_dart(&folder, || {
            let members = members.iter().flat_map(|member| expanded(&folder, member));
            members.filter_map(with_name).collect()
        });
        for (name, member) in members.iter() {
            if wanted.contains(name) {
                self.place(member);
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
        let Some((settings, text)) =
            settings.and_then(|path| Some((path.clone(), self.known.text(&path)?)))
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
        let known = self
            .known
            .projects_of_gradle(&settings, || projects_of_gradle(&text, &folder));
        for (name, path) in known.iter() {
            let accessor: Vec<String> = name.split(':').map(camel).collect();
            let is_used = [
                format!("\":{name}\""),
                format!("':{name}'"),
                format!("projects.{}", accessor.join(".")),
            ]
            .iter()
            .any(|sign| build.contains(sign));
            if is_used {
                self.place(path);
            }
        }
    }

    pub(super) fn follow_maven(&mut self) {
        if self.wanted_of_maven.is_empty() {
            return;
        }
        let read = self.read.iter();
        let mut starts: Vec<PathBuf> = read
            .filter(|path| path.file_name() == Some(OsStr::new("pom.xml")))
            .filter(|path| !path.starts_with(&self.dir))
            .cloned()
            .collect();
        let above = self.folders_above().into_iter();
        starts.extend(above.map(|folder| folder.join("pom.xml")));
        for start in starts {
            let tree = self.known.tree_of_maven(&start);
            let wanted = self.wanted_of_maven.iter();
            let found: Vec<PathBuf> = wanted
                .filter_map(|name| tree.get(name))
                .flatten()
                .cloned()
                .collect();
            for folder in found {
                self.place(&folder);
            }
        }
    }

    pub(super) fn follow_composer(&mut self, manifest: &Path, folder: &Path, urls: &[String]) {
        if urls.is_empty() {
            return;
        }
        let members: Vec<Arc<Members>> = urls
            .iter()
            .map(|url| self.known.members_of_composer(folder, url))
            .collect();
        let text = self.known.text(manifest);
        let needs = text.and_then(|text| needs_of(&text, &PARTS_OF_COMPOSER));
        self.chosen(&members, needs.unwrap_or_default());
    }
}
