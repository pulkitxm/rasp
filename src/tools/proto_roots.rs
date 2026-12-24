use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use rayon::prelude::*;
use serde_yaml_ng::Value as Yaml;

use super::proto::{CONFIGS, Module, is_proto};
use super::proto_names::{self, Import, Memo, Source, Sources as Copies, stays_inside};
use super::tidy_sources::cleaned;

const BUILT_IN: [&str; 20] = [
    "google/protobuf/any.proto",
    "google/protobuf/api.proto",
    "google/protobuf/c_sharp_features.proto",
    "google/protobuf/compiler/plugin.proto",
    "google/protobuf/cpp_features.proto",
    "google/protobuf/cpp_file_options.proto",
    "google/protobuf/cpp_options.proto",
    "google/protobuf/descriptor.proto",
    "google/protobuf/duration.proto",
    "google/protobuf/empty.proto",
    "google/protobuf/field_mask.proto",
    "google/protobuf/go_features.proto",
    "google/protobuf/java_features.proto",
    "google/protobuf/json_enumvalue_options.proto",
    "google/protobuf/json_options.proto",
    "google/protobuf/source_context.proto",
    "google/protobuf/struct.proto",
    "google/protobuf/timestamp.proto",
    "google/protobuf/type.proto",
    "google/protobuf/wrappers.proto",
];

#[derive(Default)]
struct Graph {
    files: BTreeSet<PathBuf>,
    importers: HashMap<PathBuf, Vec<PathBuf>>,
    outside: Vec<PathBuf>,
}

impl Graph {
    fn reaching(&self, mut queue: Vec<PathBuf>) -> BTreeSet<PathBuf> {
        let mut reaching = BTreeSet::new();
        while let Some(file) = queue.pop() {
            if reaching.insert(file.clone()) {
                queue.extend(self.importers.get(&file).into_iter().flatten().cloned());
            }
        }
        reaching
    }
}

enum Missing {
    Nowhere,
    Outside,
    Several(Vec<String>),
}

pub(super) struct Lost {
    file: PathBuf,
    line: usize,
    import: String,
    missing: Missing,
}

impl Lost {
    pub(super) fn reason(&self, root: &Path, target: &Path) -> String {
        let (line, import) = (self.line, &self.import);
        let place = if self.file == target {
            format!("line {line} imports {import}")
        } else {
            let file = crate::engine::relative(root, &self.file);
            format!("it needs {file}, where line {line} imports {import}")
        };
        match &self.missing {
            Missing::Nowhere => format!("{place}, which is not in the project"),
            Missing::Outside => {
                format!("{place}, which is not a path below an import folder")
            }
            Missing::Several(files) => format!(
                "{place}, which could be any of {}; a buf.yaml says which",
                files.join(", ")
            ),
        }
    }

    pub(super) fn is_certain(&self, target: &Path) -> bool {
        self.file == target && !matches!(self.missing, Missing::Several(_))
    }
}

pub(super) struct Needs {
    names: Names,
    pub(super) borrowed: bool,
    pub(super) lost: Option<Lost>,
}

type Names = BTreeMap<String, PathBuf>;

#[derive(Default)]
pub(super) struct Group {
    members: Vec<(String, Names)>,
    names: Names,
    files: BTreeMap<PathBuf, String>,
}

pub(super) struct Part {
    pub(super) group: Group,
    pub(super) clashing: Option<[PathBuf; 2]>,
}

impl Group {
    fn takes(&self, names: &Names) -> bool {
        names.iter().all(|(name, file)| {
            self.names.get(name).is_none_or(|held| held == file)
                && self.files.get(file).is_none_or(|held| held == name)
        })
    }

    fn add(&mut self, target: String, names: Names) {
        for (name, file) in &names {
            drop(self.names.insert(name.clone(), file.clone()));
            drop(self.files.insert(file.clone(), name.clone()));
        }
        self.members.push((target, names));
    }

    fn of(members: Vec<(String, Names)>) -> Self {
        let mut group = Self::default();
        for (target, names) in members {
            group.add(target, names);
        }
        group
    }

    pub(super) fn split(mut self, roots: &Roots) -> Vec<Part> {
        let copies = roots.in_several_folders(self.names.values());
        let mut names: BTreeMap<String, Names> = self.members.iter().cloned().collect();
        let runs = proto_names::apart(self.targets(), |target| {
            let needed = names.get(target).into_iter().flat_map(BTreeMap::values);
            needed
                .filter_map(|file| Some((file.clone(), Arc::clone(copies.get(file)?))))
                .collect()
        });
        let apart = runs.apart.into_iter().map(|run| (run, None));
        let clashing = runs.clashing.into_iter();
        let runs: Vec<(Vec<String>, Option<[PathBuf; 2]>)> = apart
            .chain(clashing.map(|(pair, run)| (run, Some(pair))))
            .collect();
        if runs.len() < 2 && runs.iter().all(|(_, clashing)| clashing.is_none()) {
            let rest = self.members.split_off(self.members.len().div_ceil(2));
            return [self.members, rest]
                .map(|members| Part {
                    group: Self::of(members),
                    clashing: None,
                })
                .into();
        }
        runs.into_iter()
            .map(|(run, clashing)| {
                let members = run.into_iter();
                Part {
                    group: Self::of(
                        members
                            .filter_map(|target| names.remove_entry(&target))
                            .collect(),
                    ),
                    clashing,
                }
            })
            .collect()
    }

    pub(super) fn take(&mut self, wanted: impl Fn(&Names) -> bool) -> Vec<PathBuf> {
        let members = std::mem::take(&mut self.members);
        let (taken, kept) = members
            .into_iter()
            .partition(|(_, names): &(String, Names)| wanted(names));
        *self = Self::of(kept);
        let taken: Vec<(String, Names)> = taken;
        taken
            .into_iter()
            .filter_map(|(target, mut names)| names.remove(&target))
            .collect()
    }

    pub(super) fn halves(mut self) -> [Self; 2] {
        let rest = self.members.split_off(self.members.len().div_ceil(2));
        [Self::of(self.members), Self::of(rest)]
    }

    pub(super) fn split_first(mut self) -> (Self, Self) {
        let rest = self.members.split_off(self.members.len().min(1));
        (Self::of(self.members), Self::of(rest))
    }

    pub(super) fn without(self, settled: &BTreeSet<String>) -> Self {
        let mut members = self.members;
        members.retain(|(target, _)| !settled.contains(target));
        Self::of(members)
    }

    pub(super) fn needs(&self, target: &str, broken: &BTreeSet<String>) -> Option<String> {
        let (_, names) = self.members.iter().find(|(member, _)| member == target)?;
        broken
            .iter()
            .find(|name| *name != target && names.contains_key(*name))
            .cloned()
    }

    pub(super) fn targets(&self) -> Vec<String> {
        self.members
            .iter()
            .map(|(target, _)| target.clone())
            .collect()
    }

    pub(super) fn original(&self, name: &str) -> Option<&Path> {
        self.names.get(name).map(PathBuf::as_path)
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.names.values()
    }

    pub(super) fn stage(&self) -> Result<tempfile::TempDir> {
        let dir = tempfile::tempdir()?;
        for (name, file) in self.names.iter().filter(|(name, _)| stays_inside(name)) {
            let staged = dir.path().join(name);
            if let Some(folder) = staged.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&staged, std::fs::read(file)?)?;
        }
        Ok(dir)
    }
}

pub(super) fn grouped(targets: Vec<(String, Needs)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (target, needs) in targets {
        match groups.iter_mut().find(|group| group.takes(&needs.names)) {
            Some(group) => group.add(target, needs.names),
            None => groups.push(Group::of(vec![(target, needs.names)])),
        }
    }
    groups
}

pub(super) struct Roots {
    root: PathBuf,
    files: OnceLock<BTreeMap<String, Vec<PathBuf>>>,
    sources: OnceLock<Sources>,
    read: Memo<PathBuf, Source>,
    modules: Memo<PathBuf, Module>,
    folders: Memo<PathBuf, Vec<PathBuf>>,
    closures: Memo<(PathBuf, PathBuf), BTreeSet<PathBuf>>,
}

#[derive(Default)]
struct Sources {
    of_file: HashMap<PathBuf, PathBuf>,
    of_folder: HashMap<PathBuf, PathBuf>,
}

fn most_named<T: Ord>(counts: BTreeMap<T, usize>) -> Option<T> {
    counts
        .into_iter()
        .rev()
        .max_by_key(|(_, count)| *count)
        .map(|(name, _)| name)
}

impl Roots {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: OnceLock::new(),
            sources: OnceLock::new(),
            read: Memo::new(),
            modules: Memo::new(),
            folders: Memo::new(),
            closures: Memo::new(),
        }
    }

    pub(super) fn read(&self, file: &Path) -> Arc<Source> {
        self.read.get(&file.to_path_buf(), || {
            let text = std::fs::read(file).unwrap_or_default();
            proto_names::read(&String::from_utf8_lossy(&text))
        })
    }

    pub(super) fn module(&self, file: &Path, find: impl FnOnce() -> Module) -> Arc<Module> {
        self.modules.get(&file.to_path_buf(), find)
    }

    pub(super) fn imported(&self, dir: &Path, file: &Path, import: &str) -> Option<PathBuf> {
        if !stays_inside(import) {
            return None;
        }
        let folders = self.folders.get(&dir.to_path_buf(), || named_folders(dir));
        let above = file.ancestors().skip(1);
        let mut found = folders
            .iter()
            .map(PathBuf::as_path)
            .chain([dir])
            .chain(above.take_while(|folder| folder.starts_with(dir)))
            .map(|folder| folder.join(import))
            .filter(|imported| imported.is_file());
        let first = found.next()?;
        if !self.read(&first).imports_itself_as(import) {
            return Some(first);
        }
        let meant = found.find(|other| !self.read(other).imports_itself_as(import));
        meant.or(Some(first))
    }

    pub(super) fn holds(&self, folder: &Path, import: &str) -> bool {
        let imported = folder.join(import);
        imported.is_file()
            && (!self.read(&imported).imports_itself_as(import)
                || self.named(import).contains(&&imported))
    }

    pub(super) fn is_nowhere(&self, file: &Path, line: usize) -> bool {
        let read = self.read(file);
        let mut imports = read.imports.iter().filter(|import| import.line == line);
        imports.all(|import| self.named(&import.name).is_empty())
    }

    fn graph(&self, dir: &Path, files: &[PathBuf]) -> Graph {
        let mut graph = Graph::default();
        let mut queue = files.to_vec();
        graph.files.extend(files.iter().cloned());
        while let Some(file) = queue.pop() {
            for import in &self.read(&file).imports {
                let imported = dir.join(&import.name);
                if stays_inside(&import.name) && self.holds(dir, &import.name) {
                    if graph.files.insert(imported.clone()) {
                        queue.push(imported.clone());
                    }
                    let importers = graph.importers.entry(imported).or_default();
                    importers.push(file.clone());
                } else if !BUILT_IN.contains(&import.name.as_str()) {
                    graph.outside.push(file.clone());
                }
            }
        }
        graph
    }

    pub(super) fn reaching_outside(&self, dir: &Path, files: &[PathBuf]) -> BTreeSet<PathBuf> {
        let graph = self.graph(dir, files);
        graph.reaching(graph.outside.clone())
    }

    pub(super) fn needed(&self, dir: &Path, files: &[PathBuf]) -> BTreeSet<PathBuf> {
        self.graph(dir, files).files
    }

    fn proven_source(&self, file: &Path) -> Option<PathBuf> {
        let source = self.read(file);
        let package: PathBuf = source.package()?.split('.').collect();
        let folder = file.parent().filter(|dir| dir.ends_with(&package))?;
        let depth = package.components().count();
        folder.ancestors().nth(depth).map(Path::to_path_buf)
    }

    pub(super) fn belong_together(&self, one: &Path, other: &Path) -> bool {
        let source = self.proven_source(one);
        one.parent() == other.parent() || source.is_some() && source == self.proven_source(other)
    }

    pub(super) fn partners(
        &self,
        root: &Path,
        dir: &Path,
        wanted: &[String],
        packages: bool,
    ) -> BTreeSet<PathBuf> {
        let mut partners: BTreeSet<PathBuf> = wanted.iter().map(|file| root.join(file)).collect();
        let folders: BTreeSet<PathBuf> = partners
            .iter()
            .filter_map(|file| Some(file.parent()?.to_path_buf()))
            .collect();
        let sources: BTreeSet<PathBuf> = partners
            .iter()
            .filter_map(|file| self.proven_source(file))
            .collect();
        let every = every(dir);
        let packages = if packages {
            self.packages_needed(dir, &partners, &every)
        } else {
            BTreeSet::new()
        };
        partners.extend(every.into_iter().filter(|file| {
            file.parent().is_some_and(|folder| folders.contains(folder))
                || self
                    .read(file)
                    .package()
                    .is_some_and(|package| packages.contains(package))
                || self
                    .proven_source(file)
                    .is_some_and(|source| sources.contains(&source))
        }));
        partners
    }

    fn packages_needed(
        &self,
        dir: &Path,
        files: &BTreeSet<PathBuf>,
        every: &BTreeSet<PathBuf>,
    ) -> BTreeSet<String> {
        let mut holding: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for file in every {
            if let Some(package) = self.read(file).package() {
                holding
                    .entry(package.to_owned())
                    .or_default()
                    .push(file.clone());
            }
        }
        let mut packages = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut queue: Vec<PathBuf> = files.iter().cloned().collect();
        while let Some(file) = queue.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            let source = self.read(&file);
            let imports = source.imports.iter();
            queue.extend(imports.filter_map(|import| self.imported(dir, &file, &import.name)));
            if let Some(package) = source.package()
                && packages.insert(package.to_owned())
            {
                queue.extend(holding.remove(package).into_iter().flatten());
            }
        }
        packages
    }

    fn in_several_folders<'file>(&self, files: impl IntoIterator<Item = &'file PathBuf>) -> Copies {
        let sources: Vec<(&PathBuf, Arc<Source>)> = files
            .into_iter()
            .map(|file| (file, self.read(file)))
            .collect();
        let mut folders: HashMap<&str, (Option<&Path>, bool)> = HashMap::new();
        for (file, source) in &sources {
            for name in source.names() {
                let (folder, several) = folders
                    .entry(name)
                    .or_insert_with(|| (file.parent(), false));
                *several |= *folder != file.parent();
            }
        }
        let several = |name: &str| folders.get(name).is_some_and(|(_, several)| *several);
        sources
            .iter()
            .filter(|(_, source)| source.names().any(several))
            .map(|(file, source)| ((*file).clone(), Arc::clone(source)))
            .collect()
    }

    pub(super) fn contested(&self, dir: &Path, files: &[PathBuf]) -> HashMap<PathBuf, Copies> {
        let graph = self.graph(dir, files);
        let mut reached: HashMap<PathBuf, Copies> = HashMap::new();
        for (file, source) in self.in_several_folders(&graph.files) {
            for reaching in graph.reaching(vec![file.clone()]) {
                let copies = reached.entry(reaching).or_default();
                drop(copies.insert(file.clone(), Arc::clone(&source)));
            }
        }
        reached
    }

    pub(super) fn between_copies<'file>(
        &self,
        dir: &Path,
        file: &Path,
        name: &str,
        others: impl IntoIterator<Item = &'file PathBuf>,
    ) -> bool {
        let own = self.read(file);
        let mut elsewhere = Vec::new();
        for other in others.into_iter().filter(|other| *other != file) {
            if own.declares_as_well(&self.read(other), name) {
                if other.parent() == file.parent() {
                    return false;
                }
                elsewhere.push(other);
            }
        }
        let needs = |one: &Path, other: &Path| {
            let key = (dir.to_path_buf(), one.to_path_buf());
            let needed = self
                .closures
                .get(&key, || self.needed(dir, std::slice::from_ref(&key.1)));
            needed.contains(other)
        };
        !elsewhere.is_empty()
            && !own.declares_twice(name)
            && !elsewhere
                .into_iter()
                .any(|other| needs(file, other) || needs(other, file))
    }

    pub(super) fn relative(&self, file: &Path) -> String {
        crate::engine::relative(&self.root, file)
    }

    pub(super) fn every(&self) -> impl Iterator<Item = &PathBuf> {
        self.files().values().flatten()
    }

    fn files(&self) -> &BTreeMap<String, Vec<PathBuf>> {
        self.files.get_or_init(|| {
            let mut files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
            for file in super::walk(std::slice::from_ref(&self.root)) {
                let name = file.file_name().map(|name| name.to_string_lossy());
                if let Some(name) = name.filter(|name| is_proto(name)) {
                    files.entry(name.into_owned()).or_default().push(file);
                }
            }
            for found in files.values_mut() {
                found.sort();
            }
            files
        })
    }

    pub(super) fn imported_from(&self, file: &Path) -> Option<PathBuf> {
        let sources = self.sources.get_or_init(|| self.sources());
        sources
            .of_file
            .get(file)
            .or_else(|| sources.of_folder.get(file.parent()?))
            .cloned()
    }

    fn sources(&self) -> Sources {
        let files: Vec<&PathBuf> = self.every().collect();
        let read: Vec<Arc<Source>> = files.par_iter().map(|file| self.read(file)).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for import in read.iter().flat_map(|source| &source.imports) {
            *counts.entry(import.name.clone()).or_default() += 1;
        }
        let mut of_file: BTreeMap<PathBuf, BTreeMap<PathBuf, usize>> = BTreeMap::new();
        for (import, count) in counts {
            for file in self.named(&import) {
                let source = source_root(file, &import);
                if source.starts_with(&self.root) {
                    *of_file
                        .entry(file.clone())
                        .or_default()
                        .entry(source)
                        .or_default() += count;
                }
            }
        }
        let mut sources = Sources::default();
        let mut of_folder: BTreeMap<PathBuf, BTreeMap<PathBuf, usize>> = BTreeMap::new();
        for (file, counts) in of_file {
            let Some((folder, source)) = file.parent().zip(most_named(counts)) else {
                continue;
            };
            *of_folder
                .entry(folder.to_path_buf())
                .or_default()
                .entry(source.clone())
                .or_default() += 1;
            drop(sources.of_file.insert(file, source));
        }
        sources.of_folder = of_folder
            .into_iter()
            .filter_map(|(folder, counts)| Some((folder, most_named(counts)?)))
            .collect();
        sources
    }

    fn named(&self, import: &str) -> Vec<&PathBuf> {
        let name = import.rsplit('/').next().unwrap_or(import);
        let files = self.files().get(name).into_iter().flatten();
        let named: Vec<&PathBuf> = files.filter(|file| file.ends_with(import)).collect();
        let meant = named.iter().copied();
        let meant: Vec<&PathBuf> = meant
            .filter(|file| !self.read(file).imports_itself_as(import))
            .collect();
        if meant.is_empty() { named } else { meant }
    }

    fn find(&self, import: &str, wanted: &[Import]) -> Result<PathBuf, Missing> {
        let mut best: Vec<&PathBuf> = Vec::new();
        let mut most = 0;
        for file in self.named(import) {
            let source = source_root(file, import);
            let resolved = wanted
                .iter()
                .filter(|import| self.holds(&source, &import.name))
                .count();
            if resolved > most {
                best.clear();
                most = resolved;
            }
            if resolved == most {
                best.push(file);
            }
        }
        let Some((first, others)) = best.split_first() else {
            return Err(Missing::Nowhere);
        };
        let text = std::fs::read(first).ok();
        if others.iter().all(|other| std::fs::read(other).ok() == text) {
            return Ok((*first).clone());
        }
        Err(Missing::Several(
            best.into_iter()
                .map(|file| crate::engine::relative(&self.root, file))
                .collect(),
        ))
    }

    pub(super) fn needs(&self, dir: &Path, target: &str) -> Needs {
        self.gather(dir, target, false)
    }

    pub(super) fn needs_except_missing(&self, dir: &Path, target: &str) -> Needs {
        self.gather(dir, target, true)
    }

    fn gather(&self, dir: &Path, target: &str, except_missing: bool) -> Needs {
        let mut needs = Needs {
            names: BTreeMap::from([(target.to_owned(), dir.join(target))]),
            borrowed: false,
            lost: None,
        };
        let mut queue = vec![(dir.join(target), dir.to_path_buf())];
        while let Some((file, source)) = queue.pop() {
            let read = self.read(&file);
            for import in &read.imports {
                let name = &import.name;
                if needs.names.contains_key(name) {
                    continue;
                }
                let inside = stays_inside(name);
                let near = [dir, &source]
                    .into_iter()
                    .find(|folder| inside && self.holds(folder, name));
                let found = match near {
                    Some(folder) => Ok(folder.join(name)),
                    None if BUILT_IN.contains(&name.as_str()) => continue,
                    None if inside => self.find(name, &read.imports),
                    None => Err(Missing::Outside),
                };
                match found {
                    Ok(found) => {
                        let folder = source_root(&found, name);
                        needs.borrowed |= folder != dir;
                        drop(needs.names.insert(name.clone(), found.clone()));
                        queue.push((found, folder));
                    }
                    Err(Missing::Nowhere) if except_missing && file == dir.join(target) => {}
                    Err(missing) => {
                        needs.lost = Some(Lost {
                            file,
                            line: import.line,
                            import: name.clone(),
                            missing,
                        });
                        return needs;
                    }
                }
            }
        }
        needs
    }
}

pub(super) fn every(dir: &Path) -> BTreeSet<PathBuf> {
    super::paths(&[dir.to_path_buf()], |builder| {
        _ = builder.standard_filters(false);
    })
    .filter(|file| is_proto(&file.to_string_lossy()))
    .collect()
}

fn source_root(file: &Path, import: &str) -> PathBuf {
    file.ancestors()
        .nth(Path::new(import).components().count())
        .unwrap_or(file)
        .to_path_buf()
}

pub(super) fn named_folders(dir: &Path) -> Vec<PathBuf> {
    let [module, workspace] = CONFIGS.map(|config| {
        let text = std::fs::read_to_string(dir.join(config)).unwrap_or_default();
        serde_yaml_ng::from_str::<Yaml>(&text).unwrap_or_default()
    });
    let listed = |value: Option<&Yaml>| value.and_then(Yaml::as_sequence).cloned();
    let build = module.get("build");
    let modules = listed(module.get("modules")).unwrap_or_default();
    let paths = modules.iter().filter_map(|module| module.get("path"));
    let named = paths
        .cloned()
        .chain(listed(build.and_then(|build| build.get("roots"))).unwrap_or_default())
        .chain(listed(workspace.get("directories")).unwrap_or_default());
    named
        .filter_map(|name| Some(cleaned(&dir.join(name.as_str()?))))
        .filter(|folder| folder.is_dir())
        .collect()
}
