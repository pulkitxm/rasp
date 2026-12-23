use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use globset::GlobSet;
use serde_json::Value;

use super::{OUTPUT_DIRS, read_text, relative, tracked};

static SKIPPED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static NAMED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

const PACKAGE_JSON: &str = "package.json";

pub(super) fn is_source(dir: &Path, name: &str) -> bool {
    holds_source(dir)
        || ((is_swift_target(dir) || tracked::is_tracked(dir))
            && declared_output(dir, name).is_none())
}

pub(super) fn note_skip(dir: &Path) {
    if why_skipped(dir).is_some()
        && let Ok(dir) = std::path::absolute(dir)
    {
        _ = locked(&SKIPPED).insert(dir);
    }
}

fn why_skipped(dir: &Path) -> Option<&'static str> {
    let name = dir.file_name()?.to_str()?;
    if !OUTPUT_DIRS.contains(&name) || !tracked::is_tracked(dir) {
        return None;
    }
    declared_output(dir, name)
}

pub(crate) struct Skipped {
    pub(crate) dir: PathBuf,
    pub(crate) rel: String,
    by: &'static str,
}

pub(crate) fn skipped_tracked_output(root: &Path, excludes: &GlobSet) -> Vec<Skipped> {
    let Ok(root) = std::path::absolute(root) else {
        return Vec::new();
    };
    let skipped = locked(&SKIPPED).clone();
    skipped
        .into_iter()
        .filter(|dir| dir.starts_with(&root))
        .filter_map(|dir| {
            let rel = relative(&root, &dir);
            if excludes.is_match(&rel) || excludes.is_match(format!("{rel}/_")) {
                return None;
            }
            let by = why_skipped(&dir)?;
            Some(Skipped { dir, rel, by })
        })
        .collect()
}

pub(super) fn report(root: &Path, excludes: &GlobSet) {
    for Skipped { dir, by, .. } in skipped_tracked_output(root, excludes) {
        crate::skipped::report(
            &dir,
            &format!(
                "git tracks files in it, but {by} says it is build output (add it to files.exclude to silence this)"
            ),
        );
        _ = locked(&NAMED).insert(dir);
    }
}

pub(crate) fn named_a_skip_under(root: &Path) -> bool {
    std::path::absolute(root)
        .is_ok_and(|root| locked(&NAMED).iter().any(|dir| dir.starts_with(&root)))
}

fn locked(dirs: &Mutex<BTreeSet<PathBuf>>) -> MutexGuard<'_, BTreeSet<PathBuf>> {
    dirs.lock().unwrap_or_else(PoisonError::into_inner)
}

fn holds_source(dir: &Path) -> bool {
    if dir.join("CACHEDIR.TAG").is_file() {
        return false;
    }
    if dir.join("Cargo.toml").is_file()
        || dir.join("__init__.py").is_file()
        || holds_a_workspace_member(dir)
    {
        return true;
    }
    let loose: Vec<Vec<u8>> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_encoded_bytes();
            (tracked::is_source(&name) && entry.metadata().is_ok_and(|file| file.is_file()))
                .then_some(name)
        })
        .collect();
    tracked::holds_one_of(dir, &loose)
}

fn folders_above(dir: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::path::absolute(dir) else {
        return Vec::new();
    };
    let mut above = Vec::new();
    for folder in dir.ancestors().skip(1) {
        above.push(folder.to_path_buf());
        if folder.join(".git").exists() {
            break;
        }
    }
    above
}

fn read_toml(path: PathBuf) -> Option<toml::Table> {
    toml::from_str(&read_text(path).ok()?).ok()
}

fn holds_a_workspace_member(dir: &Path) -> bool {
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    folders_above(&dir).iter().any(|above| {
        crate::deadcode::cargo_members(above)
            .iter()
            .any(|member| member.starts_with(&dir))
    })
}

fn is_swift_target(dir: &Path) -> bool {
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    dir.ancestors().skip(1).any(|folder| {
        folder
            .file_name()
            .is_some_and(|name| name == "Sources" || name == "Tests")
            && folder.with_file_name("Package.swift").is_file()
    })
}

const COVERAGE_REPORT: &[&str] = &[
    "lcov.info",
    "lcov-report",
    "coverage-final.json",
    "coverage-summary.json",
    "clover.xml",
    "cobertura-coverage.xml",
    "prettify.js",
    "block-navigation.js",
    ".resultset.json",
    ".last_run.json",
];

fn declared_output(dir: &Path, name: &str) -> Option<&'static str> {
    let dir = std::path::absolute(dir).ok()?;
    if dir.join("CACHEDIR.TAG").is_file() {
        return Some("CACHEDIR.TAG");
    }
    if dir.join("CMakeCache.txt").is_file() {
        return Some("CMakeCache.txt");
    }
    if name == "coverage" && COVERAGE_REPORT.iter().any(|file| dir.join(file).exists()) {
        return Some("the coverage report in it");
    }
    let parent = dir.parent()?;
    let manifests: &[&'static str] = match name {
        "target" => &["Cargo.toml", "pom.xml"],
        "build" => &[
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
        _ => &[],
    };
    manifests
        .iter()
        .find(|manifest| parent.join(manifest).is_file())
        .copied()
        .or_else(|| cargo_target_dir(&dir))
        .or_else(|| package_json_names(parent, name).then_some(PACKAGE_JSON))
        .or_else(|| tsconfig_names(parent, name).then_some("tsconfig.json"))
        .or_else(|| action_names(parent, name).then_some("action.yml"))
}

fn cargo_target_dir(dir: &Path) -> Option<&'static str> {
    folders_above(dir)
        .iter()
        .any(|above| {
            ["config.toml", "config"].iter().any(|file| {
                read_toml(above.join(".cargo").join(file))
                    .as_ref()
                    .and_then(|config| config.get("build")?.get("target-dir")?.as_str())
                    .is_some_and(|target| above.join(target) == dir)
            })
        })
        .then_some(".cargo/config.toml")
}

fn is_inside(text: &str, name: &str) -> bool {
    let mut text = text;
    while let Some(rest) = ["./", "/", "**/"]
        .iter()
        .find_map(|start| text.strip_prefix(start))
    {
        text = rest;
    }
    text.strip_prefix(name)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn value_names(value: &Value, name: &str) -> bool {
    match value {
        Value::String(text) => is_inside(text, name),
        Value::Array(items) => items.iter().any(|item| value_names(item, name)),
        Value::Object(map) => map.values().any(|item| value_names(item, name)),
        _ => false,
    }
}

fn package_json_names(parent: &Path, name: &str) -> bool {
    let Some(manifest) = read_text(parent.join(PACKAGE_JSON))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return false;
    };
    let entry_points = [
        "main", "module", "browser", "types", "typings", "exports", "files", "bin",
    ];
    entry_points
        .iter()
        .filter_map(|key| manifest.get(key))
        .any(|value| value_names(value, name))
        || manifest
            .get("scripts")
            .and_then(Value::as_object)
            .is_some_and(|scripts| {
                scripts
                    .values()
                    .filter_map(Value::as_str)
                    .any(|script| script_writes(script, name))
            })
}

const OUTPUT_FLAGS: &[&str] = &[
    "--outDir",
    "--out-dir",
    "--outdir",
    "--outfile",
    "--out-file",
    "--out",
    "--output-path",
    "-o",
    "-d",
];

const BUILDERS: &[(&str, &str, &str)] = &[
    ("react-scripts", "build", "build"),
    ("vite", "build", "dist"),
    ("ng", "build", "dist"),
    ("vue-cli-service", "build", "dist"),
    ("ncc", "build", "dist"),
    ("tsup", "", "dist"),
    ("next", "build", "out"),
    ("next", "export", "out"),
];

fn script_writes(script: &str, name: &str) -> bool {
    let words: Vec<&str> = script
        .split_whitespace()
        .map(|word| word.trim_matches(['"', '\'']))
        .collect();
    let next = |at: usize| words.get(at + 1).copied().unwrap_or_default();
    words.iter().enumerate().any(|(at, word)| {
        let flag = match word.split_once('=') {
            Some((flag, value)) => OUTPUT_FLAGS.contains(&flag) && is_inside(value, name),
            None => OUTPUT_FLAGS.contains(word) && is_inside(next(at), name),
        };
        flag || BUILDERS.iter().any(|(tool, command, output)| {
            *output == name && word == tool && (command.is_empty() || next(at) == *command)
        })
    })
}

#[cfg(feature = "js")]
fn tsconfig_names(parent: &Path, name: &str) -> bool {
    let output = parent.join(name);
    std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            (file.starts_with("tsconfig") || file.starts_with("jsconfig"))
                && file.ends_with(".json")
        })
        .flat_map(|entry| crate::deadcode::tsconfig_outputs(&entry.path()))
        .any(|folder| folder.starts_with(&output))
}

#[cfg(not(feature = "js"))]
const fn tsconfig_names(_: &Path, _: &str) -> bool {
    false
}

fn action_names(parent: &Path, name: &str) -> bool {
    ["action.yml", "action.yaml"]
        .iter()
        .filter_map(|file| read_text(parent.join(file)).ok())
        .filter_map(|text| serde_yaml_ng::from_str::<Value>(&text).ok())
        .any(|action| {
            action.get("runs").is_some_and(|runs| {
                ["main", "pre", "post"]
                    .iter()
                    .filter_map(|key| runs.get(key))
                    .any(|value| value_names(value, name))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::{is_inside, script_writes};

    #[test]
    fn a_path_is_inside_a_folder_only_as_a_whole_part() {
        for text in [
            "dist",
            "dist/",
            "./dist/a.js",
            "/dist/a",
            "**/dist/**",
            "././dist",
        ] {
            assert!(is_inside(text, "dist"), "{text}");
        }
        for text in ["distance/a.js", "src/dist/a.js", "!dist/a", "", "."] {
            assert!(!is_inside(text, "dist"), "{text}");
        }
    }

    #[test]
    fn a_script_names_its_output_by_a_flag_or_a_known_builder() {
        for (script, name) in [
            ("tsc --outDir dist", "dist"),
            ("esbuild a.js --bundle --outfile=dist/a.js", "dist"),
            ("babel src -d build", "build"),
            ("tsc -p . --outDir=./build/esm", "build"),
            ("swc src --out-dir 'dist'", "dist"),
            ("rimraf x && react-scripts build", "build"),
            ("vite build", "dist"),
            ("tsup src/index.ts", "dist"),
            ("next build && next export", "out"),
        ] {
            assert!(script_writes(script, name), "{script}");
        }
        for (script, name) in [
            ("node build/bundle.js", "build"),
            ("vite", "dist"),
            ("vite build", "build"),
            ("eslint dist", "dist"),
            ("tsc --outDir lib", "dist"),
            ("echo --outDir", "dist"),
        ] {
            assert!(!script_writes(script, name), "{script}");
        }
    }
}
