use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Pubspec {
    name: String,
    dependencies: Option<serde_yaml_ng::Mapping>,
    dev_dependencies: Option<serde_yaml_ng::Mapping>,
    dependency_overrides: Option<serde_yaml_ng::Mapping>,
}

fn pubspec(package: &Path) -> Option<Pubspec> {
    let text = crate::engine::read_text(package.join("pubspec.yaml")).ok()?;
    serde_yaml_ng::from_str(&text).ok()
}

pub(super) struct Members(Vec<(PathBuf, Pubspec)>);

impl Members {
    pub(super) fn under(root: &Path) -> Self {
        let found = ignore::WalkBuilder::new(root)
            .require_git(false)
            .build()
            .flatten()
            .filter(|entry| entry.file_name() == "pubspec.yaml")
            .filter_map(|entry| {
                let dir = entry.path().parent()?;
                Some((dir.to_path_buf(), pubspec(dir)?))
            })
            .collect();
        Self(found)
    }

    pub(super) fn note_unresolved(&self, root: &Path, files: &[PathBuf], fixed: &mut super::Fixed) {
        let (unresolved, commands): (Vec<PathBuf>, Vec<&str>) = self
            .that_use(files)
            .into_iter()
            .filter_map(|package| missing(&package).map(|command| (package, command)))
            .unzip();
        if let Some(command) = commands.first() {
            let named = first_of(root, &unresolved, "package");
            fixed.note(format!(
                "the fixes were not checked against {named}: run {command} there first"
            ));
        }
    }

    pub(super) fn that_use(&self, files: &[PathBuf]) -> Vec<PathBuf> {
        let mut names: BTreeSet<String> = files
            .iter()
            .filter_map(|file| super::dart::package(file))
            .filter_map(|package| pubspec(&package))
            .map(|pubspec| pubspec.name)
            .collect();
        let mut dependents = BTreeSet::new();
        loop {
            let before = dependents.len();
            for (dir, pubspec) in &self.0 {
                let uses = [
                    &pubspec.dependencies,
                    &pubspec.dev_dependencies,
                    &pubspec.dependency_overrides,
                ]
                .into_iter()
                .flatten()
                .any(|named| names.iter().any(|name| named.contains_key(name.as_str())));
                if uses && dependents.insert(dir.clone()) {
                    _ = names.insert(pubspec.name.clone());
                }
            }
            if dependents.len() == before {
                return dependents.into_iter().collect();
            }
        }
    }
}

#[derive(Deserialize)]
struct Resolved {
    packages: Vec<ResolvedPackage>,
}

#[derive(Deserialize)]
struct ResolvedPackage {
    name: String,
}

fn knows(dir: &Path, package: &str) -> bool {
    std::fs::read(dir.join(".dart_tool/package_config.json"))
        .ok()
        .and_then(|config| serde_json::from_slice::<Resolved>(&config).ok())
        .is_some_and(|config| config.packages.iter().any(|found| found.name == package))
}

fn missing(package: &Path) -> Option<&'static str> {
    let text = crate::engine::read_text(package.join("pubspec.yaml")).ok()?;
    let pubspec: Pubspec = serde_yaml_ng::from_str(&text).unwrap_or_default();
    if package.ancestors().any(|dir| knows(dir, &pubspec.name)) {
        return None;
    }
    let dependencies: serde_yaml_ng::Mapping = pubspec
        .dependencies
        .into_iter()
        .chain(pubspec.dev_dependencies)
        .flatten()
        .collect();
    if dependencies.contains_key("flutter") {
        return Some("flutter pub get");
    }
    (!dependencies.is_empty()).then_some("dart pub get")
}

pub(super) fn first_of(root: &Path, paths: &[PathBuf], noun: &str) -> String {
    let first = paths
        .first()
        .map(|path| crate::engine::relative(root, path))
        .filter(|first| !first.is_empty())
        .unwrap_or_else(|| ".".to_owned());
    match paths.len().saturating_sub(1) {
        0 => first,
        1 => format!("{first} and 1 more {noun}"),
        more => format!("{first} and {more} more {noun}s"),
    }
}

pub(super) fn resolved(
    root: &Path,
    mut files: Vec<PathBuf>,
    fixed: &mut super::Fixed,
) -> Vec<PathBuf> {
    let mut commands: BTreeMap<PathBuf, Option<&str>> = BTreeMap::new();
    files.retain(|file| {
        super::dart::package(file).is_none_or(|package| {
            commands
                .entry(package)
                .or_insert_with_key(|package| missing(package))
                .is_none()
        })
    });
    let mut unresolved: BTreeMap<&str, Vec<PathBuf>> = BTreeMap::new();
    for (package, command) in commands {
        if let Some(command) = command {
            unresolved.entry(command).or_default().push(package);
        }
    }
    for (command, packages) in unresolved {
        fixed.fail(anyhow::anyhow!(
            "run `{command}` first in {}: without its packages dart does not know the types that a fix depends on",
            first_of(root, &packages, "package")
        ));
    }
    files
}
