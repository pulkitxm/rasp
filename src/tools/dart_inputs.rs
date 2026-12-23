use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Deserialize;

use super::tool_key::Key;

pub(super) const CONFIGS: &[&str] = &[
    "analysis_options.yaml",
    "pubspec.yaml",
    ".dart_tool/package_config.json",
    ".dart_tool/package_graph.json",
    ".jiri_root",
];

#[derive(Deserialize)]
struct PackageConfig {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(rename = "rootUri")]
    root: String,
}

struct Walked {
    path: PathBuf,
    len: u64,
    modified: u128,
}

fn is_input(name: &str) -> bool {
    super::dart::is_dart(name)
        || Path::new(name)
            .extension()
            .is_some_and(|extension| extension == "yaml")
        || name == "package_config.json"
        || name == "package_graph.json"
}

fn walk(dir: &Path) -> Option<Vec<Walked>> {
    let mut found = Vec::new();
    let entries = ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    for entry in entries {
        let entry = entry.ok()?;
        let linked = entry.path_is_symlink();
        if linked && entry.path().is_dir() && entry.depth() > 0 {
            return None;
        }
        if !entry.file_name().to_str().is_some_and(is_input) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if meta.is_file() {
            found.push(Walked {
                len: meta.len(),
                modified: meta
                    .modified()
                    .ok()?
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_nanos(),
                path: entry.into_path(),
            });
        }
    }
    Some(found)
}

fn leaves(root: &Path, file: &Path) -> Option<bool> {
    let depth = file.parent()?.strip_prefix(root).ok()?.components().count();
    let text = std::fs::read(file).ok()?;
    let climbs = |line: &[u8]| memchr::memmem::find_iter(line, b"../").count();
    Some(
        memchr::memmem::find(&text, b"file:/").is_some()
            || memchr::memmem::find(&text, b"../").is_some()
                && text.split(|byte| *byte == b'\n').any(|line| climbs(line) > depth),
    )
}

fn dependencies(config: &Path) -> Option<Vec<PathBuf>> {
    let base = url::Url::from_file_path(std::path::absolute(config).ok()?).ok()?;
    let config: PackageConfig = serde_json::from_slice(&std::fs::read(config).ok()?).ok()?;
    config
        .packages
        .iter()
        .map(|package| base.join(&package.root).ok()?.to_file_path().ok())
        .collect()
}

fn is_published(package: &Path) -> bool {
    let mut parts = package.components().rev().skip(1);
    parts.any(|part| part.as_os_str() == "hosted")
}

fn listed(files: &[Walked]) -> String {
    files
        .iter()
        .map(|file| format!("{}:{}:{}\n", file.path.display(), file.len, file.modified))
        .collect()
}

fn sources(key: &mut Key, dir: &Path) -> Option<()> {
    let files = walk(dir)?;
    for file in &files {
        if leaves(dir, &file.path)? {
            return None;
        }
    }
    key.files(files.into_iter().map(|file| file.path));
    Some(())
}

pub(super) fn add(key: &mut Key, targets: &[PathBuf]) -> Option<()> {
    super::dart::format_identity(key)?;
    let mut packages = BTreeSet::new();
    for target in targets {
        let dir = if target.is_dir() {
            target.as_path()
        } else {
            target.parent()?
        };
        sources(key, dir)?;
        let config = std::path::absolute(dir)
            .ok()?
            .ancestors()
            .map(|dir| dir.join(".dart_tool").join("package_config.json"))
            .find(|config| config.is_file());
        if let Some(config) = config {
            packages.extend(dependencies(&config)?);
        }
    }
    for package in packages {
        if targets.iter().any(|target| package.starts_with(target)) {
            continue;
        }
        if is_published(&package) {
            key.part(Some(listed(&walk(&package)?)));
        } else {
            sources(key, &package)?;
        }
    }
    Some(())
}

pub(super) fn reads_more(path: &Path, bytes: &[u8]) -> bool {
    let is_options = path
        .file_name()
        .is_some_and(|name| name == "analysis_options.yaml");
    path.file_name().is_some_and(|name| name == ".jiri_root")
        || is_options && memchr::memmem::find(bytes, b"plugins").is_some()
}

#[cfg(test)]
mod tests {
    use super::leaves;

    #[test]
    fn a_file_that_may_reach_out_of_its_package_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("lib/src")).unwrap();
        let file = root.join("lib/src/a.dart");
        for (text, expected) in [
            ("import '../b.dart';\nimport '../../bin/c.dart';\n", false),
            ("import '../../../other/c.dart';\n", true),
            ("import '../x/../../../c.dart';\n", true),
            ("import 'file:///c.dart';\n", true),
            ("", false),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(leaves(root, &file), Some(expected), "{text}");
        }
    }
}
