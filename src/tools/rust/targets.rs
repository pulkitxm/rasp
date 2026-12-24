use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use super::{Checked, compile_error, manifest};
use crate::diagnostic::Severity;

#[derive(Deserialize)]
pub(super) struct Target {
    #[serde(default)]
    kind: Vec<String>,
    #[serde(default)]
    name: String,
    pub(super) src_path: PathBuf,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}

impl Target {
    pub(super) fn unit(&self, package: &str) -> String {
        let (folder, id) = package.split_once('#').unwrap_or(("", package));
        let package = id.split_once('@').map_or_else(
            || folder.rsplit('/').next().unwrap_or_default(),
            |(name, _)| name,
        );
        let kind = match self.kind.first().map(String::as_str) {
            Some(kind @ ("bin" | "test" | "bench" | "example")) => {
                format!("{kind} \"{}\"", self.name)
            }
            Some("custom-build") => "build script".to_owned(),
            _ => "lib".to_owned(),
        };
        format!("`{package}` ({kind}")
    }
}

#[derive(Deserialize)]
struct Dependency {
    #[serde(default)]
    features: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct Package {
    manifest_path: PathBuf,
    targets: Vec<Target>,
    #[serde(default)]
    features: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

impl Package {
    fn asked(&self) -> impl Iterator<Item = &str> {
        let of_dependencies = self.dependencies.iter().flat_map(|found| &found.features);
        let through_features = self
            .features
            .values()
            .flatten()
            .filter_map(|feature| Some(feature.split_once('/')?.1));
        of_dependencies.map(String::as_str).chain(through_features)
    }

    fn features_that_can_be_on<'a>(&'a self, asked: &BTreeSet<&'a str>) -> BTreeSet<&'a str> {
        let mut on = BTreeSet::new();
        let mut left: Vec<&str> = asked.iter().copied().chain(["default"]).collect();
        while let Some(feature) = left.pop() {
            if on.insert(feature) {
                let more = self.features.get(feature).into_iter().flatten();
                left.extend(more.map(String::as_str));
            }
        }
        on
    }
}

type Pattern = LazyLock<Option<Regex>>;

static MODULE: Pattern = LazyLock::new(|| {
    Regex::new(
        r"(?m)^[ \t]*((?:#\[[^\]]*\]\s*|//[^\n]*\n\s*)*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(?:r#)?(\w+)\s*([;{])",
    )
    .ok()
});
static PATH: Pattern = LazyLock::new(|| Regex::new(r#"\bpath\s*=\s*"([^"]+)""#).ok());
static INCLUDE: Pattern = LazyLock::new(|| Regex::new(r#"\binclude!\s*[({\[]\s*"([^"]+)""#).ok());
static TEST: Pattern =
    LazyLock::new(|| Regex::new(r"#\s*!?\[\s*(?:test\s*[\](]|(?:\w+::)+test\b|cfg\s*(\())").ok());

fn needs_test(condition: &str) -> bool {
    let mut opened = Vec::new();
    let mut in_text = false;
    let mut word = String::new();
    for letter in condition.chars() {
        if letter == '"' {
            in_text = !in_text;
        } else if !in_text && (letter == '_' || letter.is_alphanumeric()) {
            word.push(letter);
            continue;
        }
        let word = std::mem::take(&mut word);
        if in_text {
            continue;
        }
        if word == "test" && opened.iter().filter(|is_not| **is_not).count() % 2 == 0 {
            return true;
        }
        match letter {
            '(' => opened.push(word == "not"),
            ')' => {
                _ = opened.pop();
                if opened.is_empty() {
                    return false;
                }
            }
            _ => {}
        }
    }
    false
}

fn is_test(text: &str) -> bool {
    let code: Vec<&str> = text
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect();
    let code = code.join("\n");
    TEST.iter()
        .flat_map(|test| test.captures_iter(&code))
        .any(|found| {
            found
                .get(1)
                .is_none_or(|start| needs_test(code.get(start.start()..).unwrap_or_default()))
        })
}

fn has_test_code(text: &str) -> bool {
    let without_declared_modules = MODULE.as_ref().map(|module| {
        module.replace_all(text, |found: &regex::Captures<'_>| {
            let is_declared = &found[3] == ";";
            if is_declared { "" } else { &found[0] }.to_owned()
        })
    });
    is_test(without_declared_modules.as_deref().unwrap_or(text))
}

struct Declared {
    path: PathBuf,
    owns_its_folder: bool,
    is_test: bool,
}

fn declared(file: &Path, dir: &Path, below: &Path, text: &str) -> Vec<Declared> {
    let mut found = Vec::new();
    let mut add = |path: PathBuf, owns_its_folder: bool, is_test: bool| {
        let path = dunce::canonicalize(path).ok().filter(|path| path != file);
        let is_found = path.is_some();
        found.extend(path.map(|path| Declared {
            path,
            owns_its_folder,
            is_test,
        }));
        is_found
    };
    let paths = |pattern: &'static Pattern, text: &str| -> Vec<PathBuf> {
        pattern
            .iter()
            .flat_map(|pattern| pattern.captures_iter(text))
            .map(|path| dir.join(&path[1]))
            .collect()
    };
    for path in paths(&INCLUDE, text) {
        _ = add(path, true, false);
    }
    let mut folders = vec![(below.to_path_buf(), false)];
    for module in MODULE.iter().flat_map(|module| module.captures_iter(text)) {
        let (attributes, name) = (&module[1], &module[2]);
        let is_test = is_test(attributes);
        if &module[3] == "{" {
            let nested: Vec<_> = folders
                .iter()
                .map(|(folder, in_test)| (folder.join(name), *in_test || is_test))
                .filter(|(folder, _)| folder.is_dir())
                .collect();
            folders.extend(nested);
            continue;
        }
        let named = paths(&PATH, attributes);
        if !named.is_empty() {
            for path in named {
                _ = add(path, true, is_test);
            }
            continue;
        }
        for (folder, in_test) in &folders {
            let is_test = is_test || *in_test;
            if !add(folder.join(format!("{name}.rs")), false, is_test) {
                _ = add(folder.join(name).join("mod.rs"), true, is_test);
            }
        }
    }
    found
}

fn modules(source: &Path, with_tests: bool) -> BTreeSet<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut left = vec![(source.to_path_buf(), true)];
    while let Some((file, owns_its_folder)) = left.pop() {
        let (Ok(text), Some(dir)) = (std::fs::read_to_string(&file), file.parent()) else {
            continue;
        };
        if !seen.insert(file.clone()) {
            continue;
        }
        let below = if owns_its_folder {
            dir.to_path_buf()
        } else {
            file.with_extension("")
        };
        left.extend(
            declared(&file, dir, &below, &text)
                .into_iter()
                .filter(|module| with_tests || !module.is_test)
                .map(|module| (module.path, module.owns_its_folder)),
        );
    }
    seen
}

struct Sources {
    root: PathBuf,
    package: PathBuf,
    is_build: bool,
    is_off: bool,
    has_unit_tests: bool,
    files: BTreeSet<PathBuf>,
    tests: BTreeSet<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    All,
    WithoutTests,
    Nothing,
}

impl Sources {
    fn reach(&self, file: &Path, checked: &Checked) -> Reach {
        if !checked.reached.contains(&self.root) {
            return Reach::Nothing;
        }
        let holds_tests = || {
            self.tests.contains(file)
                || std::fs::read_to_string(file).is_ok_and(|text| has_test_code(&text))
        };
        if self.has_unit_tests && !checked.tested.contains(&self.root) && holds_tests() {
            Reach::WithoutTests
        } else {
            Reach::All
        }
    }
}

fn sources<'a>(package: &'a Package, asked: &BTreeSet<&'a str>) -> Vec<Sources> {
    const OTHER_KINDS: [&str; 4] = ["test", "bench", "example", "custom-build"];
    let on = package.features_that_can_be_on(asked);
    let Ok(manifest) = dunce::canonicalize(&package.manifest_path) else {
        return Vec::new();
    };
    package
        .targets
        .iter()
        .filter_map(|target| {
            let root = dunce::canonicalize(&target.src_path).ok()?;
            let files = modules(&root, true);
            Some(Sources {
                tests: &files - &modules(&root, false),
                files,
                is_build: target.kind == ["custom-build"],
                is_off: !target
                    .required_features
                    .iter()
                    .all(|feature| on.contains(feature.as_str())),
                has_unit_tests: !target
                    .kind
                    .iter()
                    .any(|kind| OTHER_KINDS.contains(&kind.as_str())),
                package: manifest.clone(),
                root,
            })
        })
        .collect()
}

fn nearest<'a>(targets: &'a [Sources], file: &Path) -> Vec<&'a Sources> {
    let package = manifest(file);
    let near = |target: &Sources| {
        target
            .root
            .parent()
            .filter(|dir| file.starts_with(dir))
            .map(|dir| dir.components().count())
    };
    let mut owners: Vec<&Sources> = targets
        .iter()
        .filter(|target| {
            !target.is_build && !target.is_off && package.as_ref() == Some(&target.package)
        })
        .collect();
    let nearest = owners.iter().filter_map(|target| near(target)).max();
    owners.retain(|target| near(target) == nearest);
    owners
}

pub(super) fn unlinted(
    root: &Path,
    packages: &[Package],
    files: &[PathBuf],
    checked: &Checked,
) -> BTreeMap<String, bool> {
    let asked: BTreeSet<&str> = packages.iter().flat_map(Package::asked).collect();
    let targets: Vec<Sources> = packages
        .iter()
        .flat_map(|package| sources(package, &asked))
        .collect();
    let wrong: BTreeSet<PathBuf> = checked
        .found
        .iter()
        .filter(|item| item.severity == Severity::Error)
        .filter(|item| {
            let rule = item.rule.strip_prefix("rustc/");
            rule.is_some_and(|code| code == "rustc" || compile_error(code))
        })
        .filter_map(|item| dunce::canonicalize(root.join(&item.path)).ok())
        .collect();
    let base = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut unlinted: BTreeMap<String, bool> = BTreeMap::new();
    for file in files {
        let Ok(file) = dunce::canonicalize(file) else {
            continue;
        };
        let owners: Vec<&Sources> = targets
            .iter()
            .filter(|target| target.files.contains(&file))
            .collect();
        let missed: Vec<(&Sources, Reach)> = if owners.is_empty() {
            nearest(&targets, &file)
        } else {
            owners.clone()
        }
        .into_iter()
        .filter(|target| !target.is_off)
        .map(|target| (target, target.reach(&file, checked)))
        .collect();
        let is_linted = !owners.is_empty() && missed.iter().any(|(_, reach)| *reach == Reach::All);
        if is_linted {
            continue;
        }
        for (target, reach) in missed {
            if reach == Reach::All || !target.files.is_disjoint(&wrong) {
                continue;
            }
            let only_tests = reach == Reach::WithoutTests;
            _ = unlinted
                .entry(crate::engine::relative(&base, &target.root))
                .and_modify(|known| *known &= only_tests)
                .or_insert(only_tests);
        }
    }
    unlinted
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{has_test_code, is_test, modules};

    #[test]
    fn the_modules_of_a_target_are_found_as_rust_finds_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        for (name, text) in [
            (
                "lib.rs",
                "mod a;\npub(crate) mod outer {\n    pub mod inner;\n}\n#[cfg(test)] // help\nmod helped;\n#[cfg(all(test, unix))]\nmod tests {\n    mod nested;\n}\n#[path = \"odd.rs\"]\nmod even;\n#[cfg(not(test))]\nmod real;\ninclude!(\"table.rs\");\n",
            ),
            ("a.rs", "mod b;\n"),
            ("a/b.rs", ""),
            ("outer/inner.rs", ""),
            ("helped/mod.rs", "mod deep;\n"),
            ("helped/deep.rs", ""),
            ("tests/nested.rs", ""),
            ("odd.rs", "mod beside;\n"),
            ("beside.rs", ""),
            ("real.rs", ""),
            ("table.rs", ""),
            ("unused.rs", ""),
        ] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let named = |names: &[&str]| -> BTreeSet<_> {
            names
                .iter()
                .map(|name| dunce::canonicalize(root.join(name)).unwrap())
                .collect()
        };
        let plain = [
            "lib.rs",
            "a.rs",
            "a/b.rs",
            "outer/inner.rs",
            "odd.rs",
            "beside.rs",
            "real.rs",
            "table.rs",
        ];
        let tests = ["helped/mod.rs", "helped/deep.rs", "tests/nested.rs"];
        assert_eq!(modules(&root.join("lib.rs"), false), named(&plain));
        assert_eq!(
            modules(&root.join("lib.rs"), true),
            named(&[&plain[..], &tests[..]].concat())
        );
    }

    #[test]
    fn only_code_for_tests_is_a_test() {
        for text in [
            "#[test]\nfn a() {}",
            "#[tokio::test]\nasync fn a() {}",
            "#[cfg(any(test, feature = \"x\"))]",
            "#![cfg(test)]",
            "#[cfg(all(unix, not(not(test))))]",
        ] {
            assert!(is_test(text), "{text}");
        }
        for text in [
            "#[cfg(not(test))]",
            "#[cfg(not(any(test, miri)))]\nmod test;",
            "#[cfg(feature = \"test\")]",
            "/// Runs in a `#[test]` too.\nmod clock;",
            "fn test() {}",
            "#[cfg(unix)]\nfn test() {}",
        ] {
            assert!(!is_test(text), "{text}");
        }
        assert!(!has_test_code("#[cfg(test)]\nmod tests;\n"));
        assert!(has_test_code("#[cfg(test)]\nmod tests {\n}\n"));
    }
}
