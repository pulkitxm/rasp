use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use globset::GlobSet;
use serde_json::Value;

use super::{OUTPUT_DIRS, read_text, relative, tracked};
use crate::lang::Lang;

static SKIPPED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static NAMED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
static DECLARED: Mutex<BTreeMap<PathBuf, Arc<Declared>>> = Mutex::new(BTreeMap::new());
static OUTPUTS: Mutex<BTreeMap<PathBuf, Option<Why>>> = Mutex::new(BTreeMap::new());

const PACKAGE_JSON: &str = "package.json";

#[derive(Clone)]
enum Why {
    Marker(&'static str),
    Manifest(PathBuf),
    Compiled,
}

#[derive(Default)]
struct Declared {
    outputs: Vec<(PathBuf, PathBuf)>,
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

fn full(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;
    Some(normalized(dunce::simplified(&path)))
}

pub(super) fn note_skip(dir: &Path) {
    if why_skipped(dir).is_some()
        && let Some(dir) = full(dir)
    {
        _ = locked(&SKIPPED).insert(dir);
    }
}

fn why_skipped(dir: &Path) -> Option<Why> {
    let name = dir.file_name()?.to_str()?;
    if !OUTPUT_DIRS.contains(&name) || !tracked::is_tracked(dir) {
        return None;
    }
    declared_output(dir, name)
}

pub(crate) struct Skipped {
    pub(crate) dir: PathBuf,
    pub(crate) rel: String,
    why: Why,
}

pub(crate) fn skipped_tracked_output(root: &Path, excludes: &GlobSet) -> Vec<Skipped> {
    let Some(root) = full(root) else {
        return Vec::new();
    };
    let mut skips = every_skip(&root, excludes);
    skips.retain(|skipped| skipped.dir.starts_with(&root));
    skips
}

fn every_skip(root: &Path, excludes: &GlobSet) -> Vec<Skipped> {
    let skipped = locked(&SKIPPED).clone();
    skipped
        .into_iter()
        .filter(|dir| dir.is_dir())
        .filter_map(|dir| {
            let rel = relative(root, &dir);
            if excludes.is_match(&rel) || excludes.is_match(format!("{rel}/rasp-probe")) {
                return None;
            }
            let why = why_skipped(&dir)?;
            Some(Skipped { dir, rel, why })
        })
        .collect()
}

pub(super) fn report(root: &Path, excludes: &GlobSet) {
    let Some(root) = full(root) else {
        return;
    };
    for Skipped { dir, why, .. } in every_skip(&root, excludes) {
        let why = match why {
            Why::Marker(marker) => format!("{marker} says it is build output"),
            Why::Manifest(file) => format!("{} says it is build output", relative(&root, &file)),
            Why::Compiled => "its files are compiled output".to_owned(),
        };
        crate::skipped::report(
            &dir,
            &format!("git tracks files in it, but {why} (add it to files.exclude to silence this)"),
        );
        _ = locked(&NAMED).insert(dir);
    }
}

pub(crate) fn named_a_skip() -> bool {
    !locked(&NAMED).is_empty()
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
    let Some(dir) = full(dir) else {
        return Vec::new();
    };
    let above: Vec<&Path> = dir.ancestors().skip(1).collect();
    let kept = above
        .iter()
        .position(|folder| folder.join(".git").exists())
        .map_or_else(
            || {
                let here = std::env::current_dir().ok().and_then(|here| full(&here));
                let within =
                    |folder: &&&Path| here.as_ref().is_some_and(|here| folder.starts_with(here));
                above.iter().take_while(within).count().max(1)
            },
            |at| at + 1,
        );
    above
        .into_iter()
        .take(kept)
        .map(Path::to_path_buf)
        .collect()
}

fn subfolders(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    found.sort_unstable();
    found
}

fn holds_a_declared_crate(dir: &Path) -> bool {
    let Some(dir) = full(dir) else {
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
            "Makefile" | "makefile" | "GNUmakefile" => {
                read_makefile(folder, &entry.path(), &mut declared);
            }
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
            declared
                .outputs
                .push((target, folder.join(".cargo").join(file)));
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

const MOST_BRACES: usize = 4;

fn expanded(pattern: &str) -> Vec<String> {
    if pattern.matches('{').count() > MOST_BRACES {
        return vec![pattern.to_owned()];
    }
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
        .take_while(|part| !part.contains(['*', '?', '[', '{']))
        .collect();
    let literal = literal.join("/");
    (!literal.is_empty()).then_some(literal)
}

fn declare(folder: &Path, pattern: &str, by: &Path, declared: &mut Declared) {
    declared.outputs.extend(
        expanded(pattern)
            .iter()
            .filter_map(|pattern| literal_start(pattern))
            .map(|path| (normalized(&folder.join(path)), by.to_path_buf())),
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
    let manifest = folder.join(PACKAGE_JSON);
    for pattern in patterns {
        declare(folder, pattern, &manifest, declared);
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
];

const SHORT_OUTPUT_FLAGS: &[&str] = &["-o", "-d"];

const SHORT_FLAG_TOOLS: &[&str] = &[
    "babel", "cleancss", "coffee", "parcel", "postcss", "rollup", "swc", "terser", "uglifyjs",
    "webpack",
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
    let mut outputs = Vec::new();
    for command in script.split(['&', '|', ';']) {
        let words: Vec<&str> = command
            .split_whitespace()
            .map(|word| word.trim_matches(['"', '\'']))
            .collect();
        let next = |at: usize| words.get(at + 1).copied().unwrap_or_default();
        let short = words.iter().any(|word| SHORT_FLAG_TOOLS.contains(word));
        let is_output = |flag: &str| {
            OUTPUT_FLAGS.contains(&flag) || short && SHORT_OUTPUT_FLAGS.contains(&flag)
        };
        for (at, word) in words.iter().enumerate() {
            match word.split_once('=') {
                Some((flag, value)) if is_output(flag) => outputs.push(value),
                None if is_output(word) => outputs.push(next(at)),
                _ => {}
            }
            outputs.extend(
                BUILDERS
                    .iter()
                    .filter(|(tool, verb, _)| {
                        word == tool && (verb.is_empty() || next(at) == *verb)
                    })
                    .map(|(_, _, output)| *output),
            );
        }
    }
    outputs
}

fn redirect_targets(makefile: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    for recipe in makefile.lines().filter(|line| line.starts_with('\t')) {
        let mut words = recipe
            .split_whitespace()
            .take_while(|word| !word.starts_with('#'));
        while let Some(word) = words.next() {
            let target = word.strip_prefix('>').and_then(|rest| {
                let rest = rest.trim_start_matches('>');
                if rest.is_empty() {
                    words.next()
                } else {
                    Some(rest)
                }
            });
            targets.extend(target.map(|target| target.trim_matches(['"', '\'', ';'])));
        }
    }
    targets
}

fn read_makefile(folder: &Path, file: &Path, declared: &mut Declared) {
    let Ok(text) = read_text(file) else {
        return;
    };
    for target in redirect_targets(&text) {
        declare(folder, target, file, declared);
    }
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
        declare(folder, path, file, declared);
    }
}

#[cfg(feature = "js")]
fn read_tsconfig(config: &Path, declared: &mut Declared) {
    declared.outputs.extend(
        crate::deadcode::tsconfig_outputs(config)
            .iter()
            .map(|path| (normalized(path), config.to_path_buf())),
    );
}

#[cfg(not(feature = "js"))]
const fn read_tsconfig(_: &Path, _: &mut Declared) {}

fn is_swift_target(dir: &Path) -> bool {
    let Some(dir) = full(dir) else {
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

fn declared_output(dir: &Path, name: &str) -> Option<Why> {
    let dir = full(dir)?;
    if let Some(known) = locked(&OUTPUTS).get(&dir) {
        return known.clone();
    }
    let found = find_declared_output(&dir, name);
    locked(&OUTPUTS).entry(dir).or_insert(found).clone()
}

fn find_declared_output(dir: &Path, name: &str) -> Option<Why> {
    if dir.join("CACHEDIR.TAG").is_file() {
        return Some(Why::Marker("CACHEDIR.TAG"));
    }
    if dir.join("CMakeCache.txt").is_file() {
        return Some(Why::Marker("CMakeCache.txt"));
    }
    if name == "coverage" && COVERAGE_REPORT.iter().any(|file| dir.join(file).exists()) {
        return Some(Why::Marker("the coverage report in it"));
    }
    let parent = dir.parent()?;
    let manifests: &[&str] = match name {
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
        .map(|manifest| parent.join(manifest))
        .find(|manifest| manifest.is_file())
        .or_else(|| manifest_naming(dir, parent))
        .map(Why::Manifest)
        .or_else(|| holds_compiled_files(dir).then_some(Why::Compiled))
}

fn manifest_naming(dir: &Path, parent: &Path) -> Option<PathBuf> {
    let real = dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let own_package = dir.join(PACKAGE_JSON).is_file() && dir.join("src").is_dir();
    let mut folders = folders_above(dir);
    folders.extend(
        subfolders(parent)
            .into_iter()
            .filter(|folder| folder != dir),
    );
    let mut inside = None;
    let mut named = BTreeSet::new();
    for folder in &folders {
        for (path, by) in &declared_in(folder).outputs {
            let Some(below) = [dir, real.as_path()]
                .iter()
                .find_map(|dir| path.strip_prefix(dir).ok())
            else {
                continue;
            };
            if below.as_os_str().is_empty() || !own_package && is_built_into(below) {
                return Some(by.clone());
            }
            if !own_package {
                _ = named.insert(dir.join(below));
                _ = inside.get_or_insert_with(|| by.clone());
            }
        }
    }
    inside.filter(|_| !holds_hand_written_code(dir, &named))
}

fn is_built_into(below: &Path) -> bool {
    let name = below.to_string_lossy();
    below.components().count() == 1
        && (is_declaration(&name)
            || below
                .extension()
                .and_then(|end| end.to_str())
                .is_some_and(|end| EMITTED.contains(&end)))
}

fn holds_hand_written_code(dir: &Path, named: &BTreeSet<PathBuf>) -> bool {
    let files = files_in(dir);
    files.iter().any(|name| {
        !named.contains(&dir.join(name)) && matches!(origin(dir, name, &files), Origin::HandWritten)
    })
}

fn files_in(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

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

const OTHER_CODE: &[&str] = &[
    "dart", "ex", "exs", "gql", "graphql", "less", "lua", "m", "mm", "pl", "pm", "proto", "r",
    "sass", "scala", "zig",
];

const EMITTED: &[&str] = &["cjs", "css", "js", "mjs"];

const HEAD: u64 = 64 * 1024;
const TAIL: u64 = 512;

enum Origin {
    Compiled,
    HandWritten,
    Unknown,
}

fn holds_compiled_files(dir: &Path) -> bool {
    if dir.join("src").is_dir() {
        return false;
    }
    let mut pending = vec![dir.to_path_buf()];
    let mut compiled = false;
    while let Some(folder) = pending.pop() {
        pending.extend(subfolders(&folder).into_iter().filter(|inner| {
            inner.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                !OUTPUT_DIRS.contains(&name.as_ref())
                    && !NOT_THE_FOLDER_ITSELF.contains(&name.as_ref())
            })
        }));
        let files = files_in(&folder);
        for name in &files {
            match origin(&folder, name, &files) {
                Origin::Compiled => compiled = true,
                Origin::HandWritten => return false,
                Origin::Unknown => {}
            }
        }
    }
    compiled
}

fn is_declaration(name: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|end| name.ends_with(end))
}

fn origin(folder: &Path, name: &str, files: &BTreeSet<String>) -> Origin {
    let end = name
        .rsplit_once('.')
        .map_or_else(String::new, |(_, end)| end.to_ascii_lowercase());
    let emitted = EMITTED.contains(&end.as_str());
    let code = emitted
        || OTHER_CODE.contains(&end.as_str())
        || !matches!(
            Lang::detect(name),
            Lang::Json | Lang::Jsonc | Lang::Markdown | Lang::Text | Lang::Toml | Lang::Yaml
        );
    if !code {
        return Origin::Unknown;
    }
    if files.contains(&format!("{name}.map")) {
        return Origin::Compiled;
    }
    if is_declaration(name) {
        return Origin::Unknown;
    }
    if !emitted {
        return Origin::HandWritten;
    }
    if is_emitted(&folder.join(name)) {
        Origin::Compiled
    } else if name.to_ascii_lowercase().ends_with(&format!(".min.{end}")) {
        Origin::Unknown
    } else {
        Origin::HandWritten
    }
}

fn is_emitted(path: &Path) -> bool {
    let Some((head, tail)) = head_and_tail(path) else {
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
        || in_head("\nvar __defProp = Object.defineProperty;")
        || in_head("\nvar __create = Object.create;")
        || (head.len() > 4096 && head.len() > lines.saturating_mul(500))
}

fn head_and_tail(path: &Path) -> Option<(Vec<u8>, Vec<u8>)> {
    if !path.is_file() {
        return None;
    }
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
    use super::{expanded, literal_start, redirect_targets, script_outputs};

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
    fn a_brace_list_does_not_grow_without_end() {
        let pattern = "{a,b}".repeat(26);
        assert_eq!(expanded(&pattern), [pattern.as_str()]);
        assert_eq!(literal_start(&pattern), None);
    }

    #[test]
    fn a_makefile_names_its_output_by_a_redirect() {
        assert_eq!(
            redirect_targets(
                "# >>> build >>>\nx:\n\tbuild a > dist/a.yaml\n\tb >>\"out/b\"; c 2>/dev/null # d > build\n"
            ),
            ["dist/a.yaml", "out/b"]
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
        for script in [
            "docker compose up -d build",
            "curl -o build/x http://localhost",
            "node build/bundle.js",
            "vite",
            "eslint dist",
            "echo dist",
        ] {
            assert!(script_outputs(script).is_empty(), "{script}");
        }
    }
}
