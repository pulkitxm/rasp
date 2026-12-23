use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use globset::GlobSet;
use serde_json::Value;

use super::{OUTPUT_DIRS, read_text, relative, tracked};

static SKIPPED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static NAMED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static DECLARED: Mutex<BTreeMap<PathBuf, Arc<Declared>>> = Mutex::new(BTreeMap::new());
static OUTPUTS: Mutex<BTreeMap<PathBuf, Option<&str>>> = Mutex::new(BTreeMap::new());

const PACKAGE_JSON: &str = "package.json";
const COMPILED: &str = "compiled";

#[derive(Default)]
struct Declared {
    outputs: Vec<(PathBuf, &'static str)>,
    crates: BTreeSet<PathBuf>,
}

pub(crate) fn forget() {
    locked(&DECLARED).clear();
    locked(&OUTPUTS).clear();
}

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
        let why = if by == COMPILED {
            "its files are compiled output".to_owned()
        } else {
            format!("{by} says it is build output")
        };
        crate::skipped::report(
            &dir,
            &format!("git tracks files in it, but {why} (add it to files.exclude to silence this)"),
        );
        _ = locked(&NAMED).insert(dir);
    }
}

pub(crate) fn named_a_skip_under(root: &Path) -> bool {
    std::path::absolute(root)
        .is_ok_and(|root| locked(&NAMED).iter().any(|dir| dir.starts_with(&root)))
}

fn locked<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn holds_source(dir: &Path) -> bool {
    if dir.join("CACHEDIR.TAG").is_file() {
        return false;
    }
    if dir.join("Cargo.toml").is_file()
        || dir.join("__init__.py").is_file()
        || (dir.join(PACKAGE_JSON).is_file() && dir.join("src").is_dir())
        || holds_a_declared_crate(dir)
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

fn subfolders(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

fn holds_a_declared_crate(dir: &Path) -> bool {
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    folders_above(&dir).iter().any(|above| {
        declared_in(above)
            .crates
            .range(dir.clone()..)
            .next()
            .is_some_and(|path| path.starts_with(&dir))
    })
}

fn declared_in(folder: &Path) -> Arc<Declared> {
    if let Some(known) = locked(&DECLARED).get(folder) {
        return Arc::clone(known);
    }
    let mut declared = Declared::default();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        match name.to_str().unwrap_or_default() {
            ".cargo" => read_cargo_config(folder, &mut declared),
            "Cargo.toml" => read_cargo_manifest(folder, &mut declared),
            PACKAGE_JSON => read_package_json(folder, &mut declared),
            "action.yml" | "action.yaml" => read_action(folder, &entry.path(), &mut declared),
            file if (file.starts_with("tsconfig") || file.starts_with("jsconfig"))
                && Path::new(file)
                    .extension()
                    .is_some_and(|end| end.eq_ignore_ascii_case("json")) =>
            {
                read_tsconfig(&entry.path(), &mut declared);
            }
            _ => {}
        }
    }
    let declared = Arc::new(declared);
    Arc::clone(
        locked(&DECLARED)
            .entry(folder.to_path_buf())
            .or_insert(declared),
    )
}

fn read_toml(path: PathBuf) -> Option<toml::Table> {
    toml::from_str(&read_text(path).ok()?).ok()
}

fn read_cargo_config(folder: &Path, declared: &mut Declared) {
    for file in ["config.toml", "config"] {
        if let Some(target) = read_toml(folder.join(".cargo").join(file))
            .as_ref()
            .and_then(|config| config.get("build")?.get("target-dir")?.as_str())
        {
            let target = normalized(&folder.join(target));
            declared.outputs.push((target, ".cargo/config.toml"));
        }
    }
}

fn read_cargo_manifest(folder: &Path, declared: &mut Declared) {
    let Some(manifest) = read_toml(folder.join("Cargo.toml")) else {
        return;
    };
    declared
        .crates
        .extend(crate::deadcode::cargo_members(folder));
    let mut paths = Vec::new();
    cargo_paths(&manifest, &mut paths);
    declared
        .crates
        .extend(paths.iter().map(|path| normalized(&folder.join(path))));
}

fn cargo_paths(table: &toml::Table, paths: &mut Vec<String>) {
    for (key, value) in table {
        match value {
            toml::Value::String(path) if key == "path" || key == "build" => {
                paths.push(path.clone());
            }
            toml::Value::Table(inner) if key != "metadata" => cargo_paths(inner, paths),
            toml::Value::Array(items) => items
                .iter()
                .filter_map(toml::Value::as_table)
                .for_each(|item| cargo_paths(item, paths)),
            _ => {}
        }
    }
}

fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = out.pop(),
            other => out.push(other),
        }
    }
    out
}

fn expanded(pattern: &str) -> Vec<String> {
    let Some((before, rest)) = pattern.split_once('{') else {
        return vec![pattern.to_owned()];
    };
    let Some((choices, after)) = rest.split_once('}') else {
        return vec![pattern.to_owned()];
    };
    choices
        .split(',')
        .take(32)
        .flat_map(|choice| expanded(&format!("{before}{choice}{after}")))
        .collect()
}

fn literal_start(pattern: &str) -> Option<String> {
    let mut text = pattern;
    while let Some(rest) = ["./", "/", "**/"]
        .iter()
        .find_map(|start| text.strip_prefix(start))
    {
        text = rest;
    }
    if text.starts_with('!') {
        return None;
    }
    let literal: Vec<&str> = text
        .split('/')
        .take_while(|part| !part.contains(['*', '?', '[']))
        .collect();
    let literal = literal.join("/");
    (!literal.is_empty()).then_some(literal)
}

fn declare(folder: &Path, pattern: &str, by: &'static str, declared: &mut Declared) {
    declared.outputs.extend(
        expanded(pattern)
            .iter()
            .filter_map(|pattern| literal_start(pattern))
            .map(|path| (normalized(&folder.join(path)), by)),
    );
}

fn strings<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(map) => map.values().for_each(|item| strings(item, found)),
        _ => {}
    }
}

fn read_package_json(folder: &Path, declared: &mut Declared) {
    let Some(manifest) = read_text(folder.join(PACKAGE_JSON))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return;
    };
    let entry_points = [
        "main", "module", "browser", "types", "typings", "exports", "files", "bin",
    ];
    let mut patterns = Vec::new();
    entry_points
        .iter()
        .filter_map(|key| manifest.get(key))
        .for_each(|value| strings(value, &mut patterns));
    if let Some(scripts) = manifest.get("scripts").and_then(Value::as_object) {
        scripts
            .values()
            .filter_map(Value::as_str)
            .for_each(|script| patterns.extend(script_outputs(script)));
    }
    for pattern in patterns {
        declare(folder, pattern, PACKAGE_JSON, declared);
    }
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
    ("parcel", "build", "dist"),
    ("tsup", "", "dist"),
    ("webpack", "", "dist"),
    ("rollup", "", "dist"),
    ("next", "build", "out"),
    ("next", "export", "out"),
];

fn script_outputs(script: &str) -> Vec<&str> {
    let words: Vec<&str> = script
        .split_whitespace()
        .map(|word| word.trim_matches(['"', '\'']))
        .collect();
    let next = |at: usize| words.get(at + 1).copied().unwrap_or_default();
    let mut outputs = Vec::new();
    for (at, word) in words.iter().enumerate() {
        match word.split_once('=') {
            Some((flag, value)) if OUTPUT_FLAGS.contains(&flag) => outputs.push(value),
            None if OUTPUT_FLAGS.contains(word) => outputs.push(next(at)),
            _ => {}
        }
        outputs.extend(
            BUILDERS
                .iter()
                .filter(|(tool, command, _)| {
                    word == tool && (command.is_empty() || next(at) == *command)
                })
                .map(|(_, _, output)| *output),
        );
    }
    outputs
}

fn read_action(folder: &Path, file: &Path, declared: &mut Declared) {
    let Some(action) = read_text(file)
        .ok()
        .and_then(|text| serde_yaml_ng::from_str::<Value>(&text).ok())
    else {
        return;
    };
    let Some(runs) = action.get("runs") else {
        return;
    };
    for path in ["main", "pre", "post"]
        .iter()
        .filter_map(|key| runs.get(key)?.as_str())
    {
        declare(folder, path, "action.yml", declared);
    }
}

#[cfg(feature = "js")]
fn read_tsconfig(config: &Path, declared: &mut Declared) {
    declared.outputs.extend(
        crate::deadcode::tsconfig_outputs(config)
            .iter()
            .map(|path| (normalized(path), "tsconfig.json")),
    );
}

#[cfg(not(feature = "js"))]
const fn read_tsconfig(_: &Path, _: &mut Declared) {}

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
    if let Some(known) = locked(&OUTPUTS).get(&dir) {
        return *known;
    }
    let found = find_declared_output(&dir, name);
    _ = locked(&OUTPUTS).insert(dir, found);
    found
}

fn find_declared_output(dir: &Path, name: &str) -> Option<&'static str> {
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
        .or_else(|| {
            let mut folders = folders_above(dir);
            folders.extend(
                subfolders(parent)
                    .into_iter()
                    .filter(|folder| folder != dir),
            );
            folders.iter().find_map(|folder| {
                declared_in(folder)
                    .outputs
                    .iter()
                    .find(|(path, _)| path.starts_with(dir))
                    .map(|(_, by)| *by)
            })
        })
        .or_else(|| holds_compiled_files(dir).then_some(COMPILED))
}

const FILES_LOOKED_AT: usize = 200;
const DEPTH_LOOKED_AT: usize = 2;
const HEAD: u64 = 64 * 1024;
const TAIL: u64 = 512;

const NOT_THE_FOLDER_ITSELF: &[&str] = &[
    "__fixtures__",
    "__tests__",
    "fixtures",
    "node_modules",
    "test",
    "testdata",
    "tests",
    "third_party",
    "vendor",
];

fn holds_compiled_files(dir: &Path) -> bool {
    if dir.join("src").is_dir() {
        return false;
    }
    let mut pending = vec![(dir.to_path_buf(), 0)];
    let mut looked_at = 0;
    while let Some((folder, depth)) = pending.pop() {
        let mut files = BTreeSet::new();
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            match entry.file_type() {
                Ok(kind) if !kind.is_dir() => _ = files.insert(name),
                Ok(_)
                    if depth < DEPTH_LOOKED_AT
                        && !OUTPUT_DIRS.contains(&name.as_str())
                        && !NOT_THE_FOLDER_ITSELF.contains(&name.as_str()) =>
                {
                    pending.push((entry.path(), depth + 1));
                }
                _ => {}
            }
        }
        for name in &files {
            if ![".js", ".mjs", ".cjs", ".css", ".d.ts"]
                .iter()
                .any(|end| name.ends_with(end))
            {
                continue;
            }
            looked_at += 1;
            if looked_at > FILES_LOOKED_AT {
                return false;
            }
            if is_compiled(&folder, name, &files) {
                return true;
            }
        }
    }
    false
}

fn is_compiled(folder: &Path, name: &str, files: &BTreeSet<String>) -> bool {
    let minified = [(".min.js", ".js"), (".min.css", ".css")]
        .iter()
        .any(|(end, plain)| {
            name.strip_suffix(end)
                .is_some_and(|stem| files.contains(&format!("{stem}{plain}")))
        });
    if minified || files.contains(&format!("{name}.map")) {
        return true;
    }
    let Some((head, tail)) = head_and_tail(&folder.join(name)) else {
        return false;
    };
    let in_head = |mark: &str| memchr::memmem::find(&head, mark.as_bytes()).is_some();
    let lines = memchr::memchr_iter(b'\n', &head).count() + 1;
    let last_line = tail
        .trim_ascii_end()
        .rsplit(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    [
        "//# sourceMappingURL=",
        "//@ sourceMappingURL=",
        "/*# sourceMappingURL=",
    ]
    .iter()
    .any(|mark| last_line.trim_ascii_start().starts_with(mark.as_bytes()))
        || in_head("\nObject.defineProperty(exports, \"__esModule\"")
        || in_head("\nObject.defineProperty(exports, '__esModule'")
        || in_head("\n/******/ ")
        || (head.len() > 4096 && head.len() > lines.saturating_mul(500))
}

fn head_and_tail(path: &Path) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = Vec::new();
    _ = (&mut file).take(HEAD).read_to_end(&mut head).ok()?;
    let length = file.metadata().ok()?.len();
    _ = file
        .seek(SeekFrom::Start(length.saturating_sub(TAIL)))
        .ok()?;
    let mut tail = Vec::new();
    _ = file.take(TAIL).read_to_end(&mut tail).ok()?;
    Some((head, tail))
}

#[cfg(test)]
mod tests {
    use super::{expanded, literal_start, script_outputs};

    #[test]
    fn a_pattern_names_the_folder_it_starts_in() {
        for (pattern, path) in [
            ("dist", "dist"),
            ("./dist/a.js", "dist/a.js"),
            ("/dist/", "dist/"),
            ("**/dist/**", "dist"),
            ("js/dist/**/*.js", "js/dist"),
            ("../dist/main.js", "../dist/main.js"),
        ] {
            assert_eq!(literal_start(pattern).as_deref(), Some(path), "{pattern}");
        }
        for pattern in ["!dist/a", "", "*.js", "**/*"] {
            assert_eq!(literal_start(pattern), None, "{pattern}");
        }
        assert_eq!(
            expanded("js/{src,dist}/*.{js,map}"),
            [
                "js/src/*.js",
                "js/src/*.map",
                "js/dist/*.js",
                "js/dist/*.map"
            ]
        );
    }

    #[test]
    fn a_script_names_its_output_by_a_flag_or_a_known_builder() {
        for (script, output) in [
            ("tsc --outDir dist", "dist"),
            ("esbuild a.js --bundle --outfile=dist/a.js", "dist/a.js"),
            ("babel src -d build", "build"),
            ("tsc -p . --outDir=./build/esm", "./build/esm"),
            ("swc src --out-dir 'dist'", "dist"),
            ("rimraf x && react-scripts build", "build"),
            ("vite build", "dist"),
            ("tsup src/index.ts", "dist"),
            ("webpack --mode production", "dist"),
            ("rollup -c", "dist"),
            ("next build && next export", "out"),
        ] {
            assert!(script_outputs(script).contains(&output), "{script}");
        }
        for script in ["node build/bundle.js", "vite", "eslint dist", "echo dist"] {
            assert!(script_outputs(script).is_empty(), "{script}");
        }
    }
}
