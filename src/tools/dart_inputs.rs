use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use memchr::memmem::find;
use serde::Deserialize;
use serde_yaml_ng::Value;

use super::cargo_units::without_dots;
use super::dart_directives::uris;
use super::rust::canonical;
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
    name: String,
    #[serde(rename = "rootUri")]
    root: String,
    #[serde(rename = "packageUri", default)]
    library: String,
}

struct Dependency {
    name: String,
    root: PathBuf,
    library: PathBuf,
}

struct Walked {
    path: PathBuf,
    len: u64,
    modified: u128,
}

fn is_yaml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "yaml" || extension == "yml")
}

fn is_input(path: &Path) -> bool {
    is_yaml(path)
        || path
            .extension()
            .is_some_and(|extension| extension == "dart")
        || path.ends_with(".dart_tool/package_config.json")
        || path.ends_with(".dart_tool/package_graph.json")
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.') && name != "." && name != ".."
}

fn is_below_a_hidden_folder(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|rel| {
        rel.components()
            .any(|part| is_hidden(&part.as_os_str().to_string_lossy()))
    })
}

fn walk(dir: &Path) -> Option<Vec<Walked>> {
    let mut found = Vec::new();
    let entries = ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .sort_by_file_name(Ord::cmp)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    for entry in entries {
        let entry = entry.ok()?;
        if entry.path_is_symlink() && entry.path().is_dir() && entry.depth() > 0 {
            if is_below_a_hidden_folder(dir, entry.path()) {
                continue;
            }
            return None;
        }
        if !is_input(entry.path()) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if meta.is_file() {
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            found.push(Walked {
                len: meta.len(),
                modified: modified.as_nanos(),
                path: entry.into_path(),
            });
        }
    }
    Some(found)
}

fn is_outside(depth: usize, uri: &str) -> bool {
    if uri.starts_with("dart:") {
        return false;
    }
    let Ok(uri) = percent_encoding::percent_decode_str(uri).decode_utf8() else {
        return true;
    };
    if uri.is_empty() {
        return false;
    }
    if !uri.ends_with(".dart") || uri.contains(['\\', '$']) || uri.split('/').any(is_hidden) {
        return true;
    }
    if let Some(uri) = uri.strip_prefix("package:") {
        return uri.split('/').any(|part| part == "..");
    }
    if uri.contains(':') || uri.starts_with('/') {
        return true;
    }
    let mut left = depth;
    for part in uri.split('/') {
        match part {
            "" | "." => {}
            ".." if left == 0 => return true,
            ".." => left -= 1,
            _ => left += 1,
        }
    }
    false
}

fn leaves(root: &Path, file: &Path) -> Option<bool> {
    let folder = file.parent()?.strip_prefix(root).ok()?;
    let folders: Vec<_> = folder.components().map(Component::as_os_str).collect();
    let package = folders
        .windows(2)
        .position(|part| part == ["build", "generated"]);
    let depth = folders.len() - package.map_or(0, |at| folders.len().min(at + 3));
    let bytes = std::fs::read(file).ok()?;
    Some(uris(&bytes)?.iter().any(|uri| is_outside(depth, uri)))
}

fn dependencies(config: &Path) -> Option<Vec<Dependency>> {
    let base = url::Url::from_file_path(std::path::absolute(config).ok()?).ok()?;
    let config: PackageConfig = serde_json::from_slice(&std::fs::read(config).ok()?).ok()?;
    config
        .packages
        .into_iter()
        .map(|package| {
            let root = base.join(&package.root).ok()?.to_file_path().ok()?;
            Some(Dependency {
                library: root.join(package.library),
                name: package.name,
                root,
            })
        })
        .collect()
}

fn included(options: &Path, packages: &[Dependency]) -> Option<Vec<PathBuf>> {
    let Ok(text) = std::fs::read_to_string(options) else {
        return Some(Vec::new());
    };
    if !text.contains("include") {
        return Some(Vec::new());
    }
    let Value::Mapping(map) = serde_yaml_ng::from_str(&text).ok()? else {
        return Some(Vec::new());
    };
    let uris = match map.get("include") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Sequence(uris)) => uris.iter().map(Value::as_str).collect::<Option<_>>()?,
        Some(uri) => vec![uri.as_str()?],
    };
    let mut found = Vec::new();
    for uri in uris {
        if let Some((name, path)) = uri
            .strip_prefix("package:")
            .and_then(|uri| uri.split_once('/'))
        {
            let named = packages.iter().filter(|package| package.name == name);
            found.extend(named.map(|package| package.library.join(path)));
        } else if uri.contains([':', '%', '\\']) {
            return None;
        } else {
            found.push(options.parent()?.join(uri));
        }
    }
    Some(found)
}

fn options(key: &mut Key, mut queue: Vec<PathBuf>, packages: &[Dependency]) -> Option<()> {
    let mut known = BTreeSet::new();
    while let Some(options) = queue.pop() {
        let options = without_dots(&options);
        if known.insert(options.clone()) {
            let bytes = std::fs::read(&options).unwrap_or_default();
            if find(&bytes, b"plugins").is_some() {
                return None;
            }
            queue.extend(included(&options, packages)?);
        }
    }
    key.files(known);
    Some(())
}

fn published() -> Option<PathBuf> {
    let named = std::env::var_os("PUB_CACHE").filter(|dir| !dir.is_empty());
    let cache = named.map(PathBuf::from).or_else(|| {
        if cfg!(windows) {
            Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Pub/Cache"))
        } else {
            Some(std::env::home_dir()?.join(".pub-cache"))
        }
    })?;
    Some(canonical(&cache.join("hosted")))
}

fn listed(files: &[Walked]) -> String {
    let lines: Vec<String> = files
        .iter()
        .map(|file| format!("{}:{}:{}", file.path.display(), file.len, file.modified))
        .collect();
    lines.join("\n")
}

fn scalars<'v>(value: &'v Value, is_asset: bool, found: &mut BTreeSet<(&'v str, bool)>) {
    match value {
        Value::String(text) => _ = found.insert((text, is_asset)),
        Value::Sequence(items) => {
            for item in items {
                scalars(item, is_asset, found);
            }
        }
        Value::Mapping(map) => {
            for (name, item) in map {
                scalars(item, is_asset || name.as_str() == Some("assets"), found);
            }
        }
        Value::Tagged(tagged) => scalars(&tagged.value, is_asset, found),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn has_variant(asset: &Path) -> bool {
    let (Some(dir), Some(name)) = (asset.parent(), asset.file_name()) else {
        return false;
    };
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .filter_map(Result::ok)
            .any(|entry| entry.path().join(name).is_file())
    })
}

fn named_paths(pubspec: &Path) -> Option<String> {
    let dir = pubspec.parent()?;
    let value: Value = serde_yaml_ng::from_slice(&std::fs::read(pubspec).ok()?).ok()?;
    let mut names = BTreeSet::new();
    scalars(&value, false, &mut names);
    let stated: Vec<String> = names
        .into_iter()
        .map(|(name, is_asset)| {
            let path = dir.join(name);
            let missing = path.ancestors().take_while(|path| !path.exists()).count();
            let is_found = missing == 0 || is_asset && has_variant(&path);
            let holds_package = path.join("pubspec.yaml").is_file();
            format!(
                "{name}:{missing}:{is_found}:{}:{holds_package}",
                path.is_dir()
            )
        })
        .collect();
    Some(stated.join("\n"))
}

fn sources(key: &mut Key, dir: &Path) -> Option<Vec<PathBuf>> {
    let files: Vec<PathBuf> = walk(dir)?.into_iter().map(|file| file.path).collect();
    for file in &files {
        let is_dart = file
            .extension()
            .is_some_and(|extension| extension == "dart");
        if is_dart && leaves(dir, file)? {
            return None;
        }
        if file.ends_with("pubspec.yaml") {
            key.part(named_paths(file))?;
        }
    }
    key.files(files.iter().cloned());
    Some(files)
}

pub(super) fn add(key: &mut Key, targets: &[PathBuf]) -> Option<()> {
    super::dart::format_identity(key)?;
    let mut configs = BTreeSet::new();
    let mut settings = Vec::new();
    for target in targets {
        let target = std::path::absolute(target).ok()?;
        let dir = if target.is_dir() {
            target.as_path()
        } else {
            target.parent()?
        };
        let files = sources(key, dir)?;
        let nearest = |name: &str| {
            let above = dir.ancestors().map(|dir| dir.join(name));
            above.into_iter().find(|path| path.is_file())
        };
        settings.extend(nearest("analysis_options.yaml"));
        configs.extend(nearest(".dart_tool/package_config.json"));
        for file in files {
            if file.ends_with("analysis_options.yaml") {
                settings.push(file);
            } else if file.ends_with(".dart_tool/package_config.json") {
                _ = configs.insert(file);
            }
        }
    }
    let mut packages = Vec::new();
    let mut libraries = BTreeSet::new();
    for config in configs {
        packages.extend(dependencies(&config)?);
        let generated = config.with_file_name("build").join("generated");
        if let Ok(packages) = std::fs::read_dir(generated) {
            let packages = packages.filter_map(Result::ok).map(|entry| entry.path());
            libraries.extend(packages.filter(|path| path.is_dir()));
        }
    }
    options(key, settings, &packages)?;
    for package in packages {
        key.file(package.root.join("pubspec.yaml"));
        _ = libraries.insert(package.library);
    }
    let published = published();
    let targets: Vec<PathBuf> = targets.iter().map(|target| canonical(target)).collect();
    for library in libraries {
        let place = canonical(&library);
        if targets.iter().any(|target| place.starts_with(target)) {
            continue;
        }
        if !library.is_dir() {
            key.part(Some(format!("no {}", library.display())))?;
        } else if published.as_ref().is_some_and(|dir| place.starts_with(dir)) {
            key.part(Some(listed(&walk(&library)?)))?;
        } else {
            drop(sources(key, &library)?);
        }
    }
    Some(())
}

pub(super) fn reads_more(path: &Path) -> bool {
    path.ends_with(".jiri_root")
}

#[cfg(test)]
mod tests {
    use super::leaves;

    #[test]
    fn a_file_that_may_reach_out_of_its_package_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("lib/src")).unwrap();
        for (name, text, expected) in [
            ("a.dart", "", false),
            (
                "a.dart",
                "import '../b.dart';\nimport '../../bin/c.dart';\n",
                false,
            ),
            ("a.dart", "var a = '../../../../x';\n", false),
            ("a.dart", "import '../../../other/c.dart';\n", true),
            ("a.dart", "import '../x/../../../c.dart';\n", true),
            ("a.dart", "import '%2e%2e/../../c.dart';\n", true),
            ("a.dart", "import '../../'\n  '../c.dart';\n", true),
            ("a.dart", "import '\\x2e./c.dart';\n", true),
            ("a.dart", "import 'file:///c.dart';\n", true),
            ("a.dart", "import '/c.dart';\n", true),
            ("a.dart", "import 'b.txt';\n", true),
            ("a.dart", "import '' as self;\n", false),
            ("a.dart", "import 'package:a/../../b.dart';\n", true),
            ("a.dart", "@A<int>()\nimport '../../../c.dart';\n", true),
            (
                "a.dart",
                "/// @docImport '%2e%2e/../../c.dart';\nlibrary;\n",
                true,
            ),
            (
                "a.dart",
                "import 'dart:io';\nimport 'package:a/a.dart';\n",
                false,
            ),
            (
                "a.dart",
                "/// @docImport '../../../c.dart';\nlibrary;\n",
                true,
            ),
        ] {
            let file = root.join("lib/src").join(name);
            std::fs::write(&file, text).unwrap();
            assert_eq!(leaves(root, &file), Some(expected), "{text}");
        }
    }
}
