use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, Result};
use rasp_rustfmt::{Module, Modules, declared_modules, may_skip_modules};
use rayon::iter::{IntoParallelIterator as _, IntoParallelRefIterator as _, ParallelIterator as _};

use super::rust::is_rust;

pub(super) const MODULES: &str = "rustfmt modules";

const TARGET_FOLDERS: &[(&str, &str)] = &[
    ("bin", "src/bin"),
    ("test", "tests"),
    ("example", "examples"),
    ("bench", "benches"),
];

fn entries(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    rasp_write::folder_if_allowed(dir).into_iter()
}

fn holds_sources(folder: &Path) -> bool {
    let is_foreign = folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.') || name == "node_modules");
    !is_foreign
        && !["Cargo.toml", "CACHEDIR.TAG"]
            .iter()
            .any(|name| rasp_write::exists(&folder.join(name)))
}

fn sources(package: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![package.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in entries(&folder) {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if holds_sources(&path) {
                    folders.push(path);
                }
            } else if has_rust_extension(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn has_rust_extension(path: &Path) -> bool {
    is_rust(&path.to_string_lossy())
}

fn roots(package: &Path, manifest: &toml::Table) -> Vec<PathBuf> {
    let mut roots = vec![
        package.join("src/lib.rs"),
        package.join("src/main.rs"),
        package.join("build.rs"),
    ];
    let build = manifest
        .get("package")
        .and_then(|package| package.get("build"));
    let library = manifest.get("lib").and_then(|target| target.get("path"));
    let targets = TARGET_FOLDERS
        .iter()
        .filter_map(|(kind, _)| manifest.get(*kind)?.as_array())
        .flatten()
        .filter_map(|target| target.get("path"));
    roots.extend(
        build
            .into_iter()
            .chain(library)
            .chain(targets)
            .filter_map(toml::Value::as_str)
            .map(|path| normal(&package.join(path))),
    );
    for (_, folder) in TARGET_FOLDERS {
        for entry in entries(&package.join(folder)) {
            let path = entry.path();
            if has_rust_extension(&path) {
                roots.push(path);
            } else {
                roots.push(path.join("main.rs"));
            }
        }
    }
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

    fn root(file: PathBuf) -> Self {
        let folder = file.with_extension("");
        if folder.is_dir() {
            Self { file, folder }
        } else {
            Self::beside(file)
        }
    }

    fn named(path: &Path) -> Vec<Self> {
        [
            Self {
                file: path.with_added_extension("rs"),
                folder: path.to_path_buf(),
            },
            Self::beside(path.join("mod.rs")),
        ]
        .into_iter()
        .filter(|source| rasp_write::is_file(&source.file))
        .collect()
    }

    fn module(&self, module: &Module) -> Vec<Self> {
        let beside = self.file.parent().unwrap_or(&self.folder);
        let has_folder = self.folder != beside;
        let mut parts = module.path.components();
        let first = parts.next();
        let is_inline = !module.is_beside && parts.clone().next().is_some();
        let skips_first = has_folder
            && is_inline
            && self.folder.exists()
            && first.is_some_and(|first| !self.folder.join(first).exists());
        let path = normal(&if module.is_beside {
            beside.join(&module.path)
        } else if skips_first {
            self.folder.join(parts)
        } else {
            self.folder.join(&module.path)
        });
        if module.is_file {
            return Some(Self::beside(path))
                .filter(|source| rasp_write::is_file(&source.file))
                .into_iter()
                .collect();
        }
        let found = Self::named(&path);
        if found.is_empty() && has_folder && !is_inline && !module.is_beside {
            return Self::named(&normal(&beside.join(&module.path)));
        }
        found
    }

    fn modules(&self, modules: &[Module]) -> Vec<Self> {
        modules
            .iter()
            .flat_map(|module| self.module(module))
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Scope {
    formatted: HashSet<PathBuf>,
    skipped: HashSet<PathBuf>,
}

impl Scope {
    pub(super) fn of<'a>(
        packages: impl Iterator<Item = (&'a Path, &'a toml::Table)>,
    ) -> Result<Self> {
        let mut scope = Self::default();
        for (package, manifest) in packages {
            if manifest.contains_key("package") {
                scope.add(package, manifest)?;
            }
        }
        Ok(scope)
    }

    fn add(&mut self, package: &Path, manifest: &toml::Table) -> Result<()> {
        let roots: HashSet<Source> = roots(package, manifest)
            .into_iter()
            .filter(|file| rasp_write::is_file(file))
            .map(Source::root)
            .collect();
        let mut files = sources(package);
        files.extend(roots.iter().map(|root| root.file.clone()));
        let skips = |file: &PathBuf| -> Result<bool> {
            let Some(text) = read(file).filter(|text| may_skip_modules(text)) else {
                return Ok(false);
            };
            let modules = modules_of(file, &text)?;
            Ok(modules.opts_out || !modules.skipped.is_empty())
        };
        let has_workers = rasp_write::has_workers();
        let may_skip = if has_workers {
            files
                .par_iter()
                .map(skips)
                .try_reduce(|| false, |one, other| Ok(one || other))?
        } else {
            let mut skip = files.iter().map(skips);
            skip.try_fold(false, |one, other| other.map(|other| one || other))?
        };
        if !may_skip {
            return Ok(());
        }
        let declared = |file: PathBuf| {
            let modules = modules_of(&file, &read(&file)?);
            Some(modules.map(|modules| (file, modules)))
        };
        let mut known: BTreeMap<PathBuf, Modules> = if has_workers {
            let known: Result<_> = files.into_par_iter().filter_map(declared).collect();
            known?
        } else {
            let known: Result<_> = files.into_iter().filter_map(declared).collect();
            known?
        };
        let mut skipped = Vec::new();
        let mut waiting: Vec<Source> = roots.iter().cloned().collect();
        let mut seen = HashSet::new();
        while let Some(source) = waiting.pop() {
            if !seen.insert(source.clone()) {
                continue;
            }
            let Some(modules) = declared_in(&source.file, &mut known)? else {
                continue;
            };
            _ = self.formatted.insert(source.file.clone());
            skipped.extend(source.modules(&modules.skipped));
            let inside = source.modules(&modules.formatted);
            if modules.opts_out && !roots.contains(&source) {
                skipped.extend(inside);
            } else {
                waiting.extend(inside);
            }
        }
        seen.clear();
        while let Some(source) = skipped.pop() {
            if !seen.insert(source.clone()) {
                continue;
            }
            if let Some(modules) = declared_in(&source.file, &mut known)? {
                skipped.extend(source.modules(&modules.skipped));
                skipped.extend(source.modules(&modules.formatted));
            }
            _ = self.skipped.insert(source.file);
        }
        Ok(())
    }

    pub(super) fn leaves_out(&self, file: &Path) -> bool {
        self.skipped.contains(file) && !self.formatted.contains(file)
    }
}

fn read(file: &Path) -> Option<String> {
    rasp_write::own_text(file)
}

fn modules_of(file: &Path, text: &str) -> Result<Modules> {
    let Some(_working) = rasp_crash::working(MODULES, file) else {
        return Ok(Modules::default());
    };
    declared_modules(text)
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("cannot find the modules of {}", file.display()))
}

fn declared_in(file: &Path, known: &mut BTreeMap<PathBuf, Modules>) -> Result<Option<Modules>> {
    if let Some(modules) = known.get(file) {
        return Ok(Some(modules.clone()));
    }
    let Some(text) = read(file) else {
        return Ok(None);
    };
    let modules = modules_of(file, &text)?;
    drop(known.insert(file.to_path_buf(), modules.clone()));
    Ok(Some(modules))
}
