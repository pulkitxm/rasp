use std::path::{Path, PathBuf};

use serde_json::Value;

pub(super) fn resolve(dir: &Path, name: &str) -> Option<PathBuf> {
    let beside = dir.join(name);
    if rasp_write::is_file(&beside) {
        return Some(beside);
    }
    if name.starts_with('.') || Path::new(name).is_absolute() {
        return None;
    }
    let after_scope = name
        .strip_prefix('@')
        .and_then(|rest| Some(rest.find('/')? + 2))
        .unwrap_or(0);
    let end = name
        .get(after_scope..)
        .and_then(|rest| rest.find('/'))
        .map_or(name.len(), |at| after_scope + at);
    let (package, inner) = name.split_at_checked(end)?;
    let real = dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    real.ancestors().chain(dir.ancestors()).find_map(|base| {
        let package = base.join("node_modules").join(package);
        let exported = exported(&package, inner).map(|path| package.join(path));
        exported
            .into_iter()
            .chain([package.join(inner.trim_start_matches('/'))])
            .find(|path| rasp_write::is_file(path))
    })
}

fn exported(package: &Path, inner: &str) -> Option<String> {
    let manifest = crate::engine::read_text(package.join("package.json")).ok()?;
    let manifest: Value = serde_json::from_str(&manifest).ok()?;
    let exports = manifest.get("exports")?;
    let wanted = format!(".{inner}");
    if let Some(entry) = exports.get(&wanted) {
        return target(entry);
    }
    if inner.is_empty() {
        return target(exports);
    }
    exports.as_object()?.iter().find_map(|(key, entry)| {
        let (before, after) = key.split_once('*')?;
        let part = wanted.strip_prefix(before)?.strip_suffix(after)?;
        Some(target(entry)?.replace('*', part))
    })
}

fn target(entry: &Value) -> Option<String> {
    match entry {
        Value::String(path) => Some(path.clone()),
        Value::Object(conditions) => conditions
            .iter()
            .filter(|(name, _)| !name.starts_with('.') && *name != "types")
            .find_map(|(_, entry)| target(entry)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn a_config_that_a_package_exports_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (name, manifest, files, wanted) in [
            (
                "plain",
                "{}",
                vec!["biome.json"],
                ("plain/biome.json", "biome.json"),
            ),
            (
                "@org/named",
                r#"{"exports":{"./biome":"./config/a.json"}}"#,
                vec!["config/a.json"],
                ("@org/named/biome", "config/a.json"),
            ),
            (
                "star",
                r#"{"exports":{"./biome/*":{"types":"./x.d.ts","default":"./config/*/biome.jsonc"}}}"#,
                vec!["config/core/biome.jsonc", "x.d.ts"],
                ("star/biome/core", "config/core/biome.jsonc"),
            ),
            (
                "@org/main",
                r#"{"exports":"./biome.json"}"#,
                vec!["biome.json"],
                ("@org/main", "biome.json"),
            ),
        ] {
            let package = root.join("node_modules").join(name);
            for file in files {
                let path = package.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "{}").unwrap();
            }
            std::fs::write(package.join("package.json"), manifest).unwrap();
            let below = root.join("packages/app");
            let (spec, file) = wanted;
            assert_eq!(resolve(&below, spec), Some(package.join(file)), "{spec}");
        }
        for gone in [
            "gone",
            "@org/gone/biome",
            "@org",
            "./gone.json",
            "plain/other.json",
        ] {
            assert_eq!(resolve(root, gone), None, "{gone}");
        }
    }
}
