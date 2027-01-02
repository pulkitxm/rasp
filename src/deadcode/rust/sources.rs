use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Captures, Regex};

static NAMED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?x)
        \#!?\[\s*(?:path|cfg_attr\([^\]]*?\bpath)\s*=\s*r?"(?<module>[^"]+)"
        | (?:\bdoc\s*=[^\]]*?\binclude_str|\b(?:include|doctest))!\s*[(\[{]\s*
          (?<package>concat!\s*\(\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*)?r?"(?<file>[^"]+)"
        | \bmod\s+(?:r\#)?(?:(?<name>[A-Za-z_]\w*)\s*(?<end>[;{])|(?<made>\$))"#,
    )
    .ok()
});

pub(super) struct Sources<'a> {
    package: &'a Path,
    text: String,
    read: BTreeSet<PathBuf>,
    waiting: Vec<PathBuf>,
}

fn targets(package: &Path, manifest: &toml::Table) -> Vec<PathBuf> {
    let build = manifest
        .get("package")
        .and_then(|package| package.get("build"));
    let build = build.into_iter().flat_map(|build| {
        let several = build.as_array().map_or_default(Vec::as_slice);
        build
            .as_str()
            .into_iter()
            .chain(several.iter().filter_map(toml::Value::as_str))
    });
    let several = ["bin", "test", "example", "bench"]
        .into_iter()
        .filter_map(|kind| manifest.get(kind)?.as_array())
        .flatten();
    let paths = manifest
        .get("lib")
        .into_iter()
        .chain(several)
        .filter_map(|target| target.get("path")?.as_str());
    ["build.rs", "src/lib.rs", "src/main.rs"]
        .into_iter()
        .chain(build)
        .chain(paths)
        .map(|path| package.join(path))
        .collect()
}

fn walker(folder: &Path) -> rasp_grep::ignore::WalkBuilder {
    let mut walk = rasp_grep::ignore::WalkBuilder::new(folder);
    _ = walk
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != "target" && entry.file_name() != ".git");
    walk
}

fn is_rust(entry: &rasp_grep::ignore::DirEntry) -> bool {
    entry
        .path()
        .extension()
        .is_some_and(|ending| ending == "rs")
        && !crate::engine::is_special(entry)
}

impl<'a> Sources<'a> {
    pub(super) fn of(
        package: &'a Path,
        manifest: &str,
        nested: &[PathBuf],
        manifests: &mut Vec<PathBuf>,
    ) -> String {
        let mut sources = Self {
            package,
            text: String::new(),
            read: BTreeSet::new(),
            waiting: targets(package, &manifest.parse().unwrap_or_default()),
        };
        for entry in crate::skipped::walked(&walker(package)) {
            let path = entry.path();
            if super::super::elsewhere::lang_of(path).is_some() {
                manifests.push(path.to_path_buf());
            }
            let is_nested = nested.iter().any(|other| {
                other != package && other.starts_with(package) && path.starts_with(other)
            });
            if !is_nested && is_rust(&entry) {
                sources.read(path, false);
            }
        }
        while let Some(path) = sources.waiting.pop() {
            if path.is_dir() {
                sources.wait_for_folder(&path);
            } else if path.is_file() && !sources.read.contains(&path) {
                let real = path.canonicalize().unwrap_or(path);
                sources.read(&real, true);
            }
        }
        sources.text
    }

    fn take(&mut self, path: &Path) -> Option<String> {
        if !self.read.insert(path.to_path_buf()) {
            return None;
        }
        let text = crate::skipped::text(path)?;
        self.text.push_str(&text);
        self.text.push('\n');
        Some(text)
    }

    fn wait_for_folder(&mut self, folder: &Path) {
        if !self.read.insert(folder.to_path_buf()) {
            return;
        }
        let mut walk = walker(folder);
        let start = folder.to_path_buf();
        _ = walk.filter_entry(move |entry| {
            entry.file_name() != "target"
                && entry.file_name() != ".git"
                && (entry.path() == start || !entry.path().join("Cargo.toml").is_file())
        });
        let found = crate::skipped::walked(&walk);
        let found = found.iter().filter(|entry| is_rust(entry));
        self.waiting
            .extend(found.map(|entry| entry.path().to_path_buf()));
    }

    fn read(&mut self, path: &Path, is_outside: bool) {
        let (Some(named), Some(text)) = (NAMED.as_ref(), self.take(path)) else {
            return;
        };
        let folder = path.parent().unwrap_or(path);
        let own = folder.join(path.file_stem().unwrap_or_default());
        let mut places = vec![folder.to_path_buf(), own.clone()];
        for inline in named.captures_iter(&text) {
            if let (Some(name), Some("{")) = (
                inline.name("name"),
                inline.name("end").map(|end| end.as_str()),
            ) {
                places.extend([folder.join(name.as_str()), own.join(name.as_str())]);
            }
        }
        let mut has_path = false;
        for found in named.captures_iter(&text) {
            let had_path = std::mem::take(&mut has_path);
            if let Some(file) = found.name("file") {
                let file = file.as_str();
                self.waiting.push(if found.name("package").is_some() {
                    self.package.join(file.trim_start_matches('/'))
                } else {
                    folder.join(file)
                });
            } else if let Some(module) = found.name("module") {
                has_path = true;
                let files = places.iter().map(|place| place.join(module.as_str()));
                self.waiting.extend(files.filter(|file| file.exists()));
            } else if is_outside && !had_path {
                self.wait_for_module(&found, folder, &places);
            }
        }
    }

    fn wait_for_module(&mut self, found: &Captures<'_>, folder: &Path, places: &[PathBuf]) {
        let part = |name: &str| found.name(name).map_or("", |part| part.as_str());
        let name = part("name");
        if part("end") == "{" {
            return;
        }
        let files = places.iter().flat_map(|place| {
            [
                place.join(format!("{name}.rs")),
                place.join(name).join("mod.rs"),
            ]
        });
        let files: Vec<PathBuf> = files.filter(|file| file.is_file()).collect();
        if name.is_empty() || files.is_empty() {
            self.waiting.push(folder.to_path_buf());
        } else {
            self.waiting.extend(files);
        }
    }
}
