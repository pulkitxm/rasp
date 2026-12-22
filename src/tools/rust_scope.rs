use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use rasp_rustfmt::{Modules, declared_modules, may_skip_modules};
use rayon::iter::{IntoParallelRefIterator as _, ParallelIterator as _};

use super::rust::is_rust;

const TARGET_FOLDERS: &[(&str, &str)] = &[
    ("bin", "src/bin"),
    ("test", "tests"),
    ("example", "examples"),
    ("bench", "benches"),
];

fn entries(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten()
}

fn sources(package: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![package.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let is_other = folder != package
            && ["Cargo.toml", "CACHEDIR.TAG", ".git"]
                .iter()
                .any(|name| folder.join(name).exists());
        if is_other {
            continue;
        }
        for entry in entries(&folder) {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if has_rust_extension(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn has_rust_extension(path: &Path) -> bool {
    path.to_str().is_some_and(is_rust)
}

fn roots(package: &Path, manifest: &toml::Table) -> Vec<PathBuf> {
    let mut roots = vec![
        package.join("src/lib.rs"),
        package.join("src/main.rs"),
        package.join("build.rs"),
    ];
    let mut named: Vec<&toml::Value> = manifest
        .get("package")
        .and_then(|package| package.get("build"))
        .into_iter()
        .chain(manifest.get("lib").and_then(|target| target.get("path")))
        .collect();
    for (kind, folder) in TARGET_FOLDERS {
        let targets = manifest.get(*kind).and_then(toml::Value::as_array);
        named.extend(
            targets
                .into_iter()
                .flatten()
                .filter_map(|target| target.get("path")),
        );
        for entry in entries(&package.join(folder)) {
            let path = entry.path();
            if has_rust_extension(&path) {
                roots.push(path);
            } else {
                roots.push(path.join("main.rs"));
            }
        }
    }
    roots.extend(
        named
            .into_iter()
            .filter_map(toml::Value::as_str)
            .map(|path| normal(&package.join(path))),
    );
    roots
}

pub(super) fn normal(path: &Path) -> PathBuf {
    let mut parts = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    parts
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Source {
    file: PathBuf,
    folder: PathBuf,
}

impl Source {
    fn beside(file: PathBuf) -> Self {
        let folder = file.parent().unwrap_or(&file).to_path_buf();
        Self { file, folder }
    }

    fn modules(&self, modules: Vec<rasp_rustfmt::Module>) -> Vec<Self> {
        let beside = self.file.parent().unwrap_or(&self.folder);
        modules
            .into_iter()
            .flat_map(|module| {
                let base = if module.is_beside {
                    beside
                } else {
                    &self.folder
                };
                let path = normal(&base.join(module.path));
                if module.is_file {
                    vec![Self::beside(path)]
                } else {
                    vec![
                        Self {
                            file: path.with_added_extension("rs"),
                            folder: path.clone(),
                        },
                        Self::beside(path.join("mod.rs")),
                    ]
                }
            })
            .filter(|source| source.file.is_file())
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Scope {
    formatted: HashSet<PathBuf>,
    skipped: HashSet<PathBuf>,
}

impl Scope {
    pub(super) fn of<'a>(packages: impl Iterator<Item = (&'a Path, &'a toml::Table)>) -> Self {
        let mut scope = Self::default();
        for (package, manifest) in packages {
            if manifest.contains_key("package") {
                scope.add(package, manifest);
            }
        }
        scope
    }

    fn add(&mut self, package: &Path, manifest: &toml::Table) {
        let opts_out = sources(package)
            .par_iter()
            .any(|file| read(file).is_some_and(|text| may_skip_modules(&text)));
        if !opts_out {
            return;
        }
        let mut known = BTreeMap::new();
        let mut skipped = Vec::new();
        let mut waiting: Vec<(Source, bool)> = roots(package, manifest)
            .into_iter()
            .map(|file| (Source::beside(file), true))
            .collect();
        let mut seen = HashSet::new();
        while let Some((source, is_root)) = waiting.pop() {
            if !seen.insert(source.clone()) {
                continue;
            }
            let Some(modules) = declared_in(&source.file, &mut known) else {
                continue;
            };
            _ = self.formatted.insert(source.file.clone());
            skipped.extend(source.modules(modules.skipped));
            let inside = source.modules(modules.formatted);
            if modules.opts_out && !is_root {
                skipped.extend(inside);
            } else {
                waiting.extend(inside.into_iter().map(|source| (source, false)));
            }
        }
        seen.clear();
        while let Some(source) = skipped.pop() {
            if !seen.insert(source.clone()) {
                continue;
            }
            if let Some(modules) = declared_in(&source.file, &mut known) {
                skipped.extend(source.modules(modules.skipped));
                skipped.extend(source.modules(modules.formatted));
            }
            _ = self.skipped.insert(source.file);
        }
    }

    pub(super) fn leaves_out(&self, file: &Path) -> bool {
        self.skipped.contains(file) && !self.formatted.contains(file)
    }
}

fn read(file: &Path) -> Option<String> {
    crate::engine::read_text(file).ok()
}

fn declared_in(file: &Path, known: &mut BTreeMap<PathBuf, Modules>) -> Option<Modules> {
    if let Some(modules) = known.get(file) {
        return Some(modules.clone());
    }
    let modules = declared_modules(&read(file)?);
    drop(known.insert(file.to_path_buf(), modules.clone()));
    Some(modules)
}
