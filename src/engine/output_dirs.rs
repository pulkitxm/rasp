use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use globset::GlobSet;
use serde_json::Value;

use super::{OUTPUT_DIRS, read_text, relative, tracked};

type Skip = (PathBuf, &'static str);

static SEEN: Mutex<BTreeSet<Skip>> = Mutex::new(BTreeSet::new());
static REPORTED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

const PACKAGE_JSON: &str = "package.json";

pub(super) fn is_source(dir: &Path, name: &str) -> bool {
    is_swift_target(dir)
        || holds_source(dir)
        || (tracked::is_tracked(dir) && declared_output(dir, name).is_none())
}

pub(super) fn note_skip(dir: &Path) {
    let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    if !OUTPUT_DIRS.contains(&name) || !tracked::is_tracked(dir) {
        return;
    }
    if let Some(by) = declared_output(dir, name) {
        _ = SEEN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((dir.to_path_buf(), by));
    }
}

pub(super) fn report(root: &Path, excludes: &GlobSet) {
    let seen = std::mem::take(&mut *SEEN.lock().unwrap_or_else(PoisonError::into_inner));
    for (dir, by) in seen {
        let rel = relative(root, &dir);
        let rel = rel.trim_start_matches("./");
        if excludes.is_match(rel) || excludes.is_match(format!("{rel}/_")) {
            continue;
        }
        crate::skipped::report(
            &dir,
            &format!(
                "git tracks files in it, but {by} says it is build output (add it to files.exclude to silence this)"
            ),
        );
        _ = REPORTED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(dir);
    }
}

pub(crate) fn skipped_tracked_output() -> bool {
    !REPORTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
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
        read_toml(above.join("Cargo.toml"))
            .as_ref()
            .and_then(|manifest| manifest.get("workspace")?.get("members")?.as_array())
            .is_some_and(|members| {
                members
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .any(|member| {
                        let fixed: PathBuf = Path::new(member)
                            .components()
                            .take_while(|part| {
                                !part.as_os_str().to_string_lossy().contains(['*', '?', '['])
                            })
                            .collect();
                        above.join(fixed).starts_with(&dir)
                    })
            })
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

const OUTPUT_FLAGS: &[&str] = &["--outDir", "--out-dir", "--outdir", "--output-path"];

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

fn tsconfig_names(parent: &Path, name: &str) -> bool {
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
        .filter_map(|entry| json5::from_str::<Value>(&read_text(entry.path()).ok()?).ok())
        .any(|config| {
            config.get("compilerOptions").is_some_and(|options| {
                ["outDir", "declarationDir", "outFile"]
                    .iter()
                    .filter_map(|key| options.get(key))
                    .any(|value| value_names(value, name))
            })
        })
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
