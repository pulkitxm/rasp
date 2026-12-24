use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Output;
use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::{FileFailure, Found, run_tool_with};
use crate::diagnostic::Severity;

pub(crate) static BUF: Tool = Tool {
    name: "buf",
    version: "1.76.0",
    env: "RASP_BUF",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Linux-x86_64",
            sha256: "a5207dc47826c273d84ce310b803e802c44d5de7d00e999ab3f240905696a0b8",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Linux-aarch64",
            sha256: "fdb1d5ab6aedbc5b87974e6266ac45c34335fc68675682809871185d0df8ed49",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Darwin-x86_64",
            sha256: "53ebb24b13a1d9073c1b0880d4becf506409188d5a7292c1b093c5fc51e2c4a6",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Darwin-arm64",
            sha256: "e911a56bc976944429e4435e754a7bcd2431354e797be622eeed891611f2664c",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/bufbuild/buf/releases/download/v1.76.0/buf-Windows-x86_64.exe",
            sha256: "afa9d3ec29d0cfe48b6e93470b77391fe2416c24ed6428a39840fe55f1361a74",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) fn is_proto(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "proto")
}

fn run(
    args: &[String],
    stdin: Option<&str>,
    dir: Option<&Path>,
    limits: crate::child::Limits,
) -> Result<Output> {
    static SETTINGS: OnceLock<Vec<(&str, PathBuf)>> = OnceLock::new();
    let binary = BUF.binary()?;
    let settings: Vec<(&str, &Path)> = SETTINGS
        .get_or_init(|| settings(&binary))
        .iter()
        .map(|(name, value)| (*name, value.as_path()))
        .collect();
    run_tool_with(&BUF, args, &settings, stdin, dir, limits)
}

fn settings(binary: &Path) -> Vec<(&'static str, PathBuf)> {
    let own = || own_folder().and_then(|folder| std::path::absolute(folder).ok());
    let mut settings = Vec::new();
    let mut path: Vec<PathBuf> = std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .collect();
    let diff = format!("diff{}", std::env::consts::EXE_SUFFIX);
    if !path.iter().any(|dir| dir.join(&diff).is_file())
        && let Some(folder) = own().map(|own| own.join("path"))
        && stand_in(binary, &folder, &diff).is_ok()
    {
        path.push(folder);
        settings.extend(std::env::join_paths(path).map(|path| ("PATH", path.into())));
    }
    if std::env::var_os("BUF_CACHE_DIR").is_none_or(|dir| dir.is_empty()) {
        let cache = etcetera::choose_base_strategy()
            .ok()
            .map(|base| base.cache_dir().join("buf"))
            .filter(|dir| dir.join("v3").is_dir() || writable(dir))
            .or_else(|| own().map(|own| own.join("cache")));
        settings.extend(cache.map(|cache| ("BUF_CACHE_DIR", cache)));
    }
    settings
}

fn own_folder() -> Option<PathBuf> {
    let installed = BUF.installed_path().ok();
    let beside = installed.as_deref().and_then(Path::parent);
    let cached = crate::cache::base_dir(Path::new("."))
        .and_then(|results| Some(results.parent()?.join(format!("buf-{}", BUF.version))));
    beside
        .map(Path::to_path_buf)
        .into_iter()
        .chain(cached)
        .find(|dir| writable(dir))
}

fn stand_in(binary: &Path, folder: &Path, name: &str) -> std::io::Result<()> {
    let target = folder.join(name);
    if target.is_file() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    let binary = binary.canonicalize()?;
    if std::fs::hard_link(&binary, &target).is_ok() || target.is_file() {
        return Ok(());
    }
    let staging = tempfile::tempdir_in(folder)?;
    let copy = staging.path().join(name);
    _ = std::fs::copy(binary, &copy)?;
    std::fs::rename(copy, target)
}

fn writable(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && tempfile::tempfile_in(dir).is_ok()
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let name = path.file_name().context("proto file has no name")?;
    let args = [
        "format".to_owned(),
        format!("--stdin-filepath={}", name.to_string_lossy()),
    ];
    let output = run(
        &args,
        Some(text),
        path.parent(),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    complete(text, String::from_utf8(output.stdout)?)
}

const BATCH: usize = 256;
const ROUNDS: usize = 4;

pub(crate) fn format_all(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    files.par_chunks(BATCH).flat_map(format_batch).collect()
}

fn format_batch(files: &[(&Path, &str)]) -> Vec<Result<String>> {
    let formatted = format_together(files).unwrap_or_default();
    files
        .par_iter()
        .enumerate()
        .map(|(index, (path, text))| {
            formatted
                .get(&index)
                .map_or_else(|| format(path, text), |after| complete(text, after.clone()))
        })
        .collect()
}

fn format_together(files: &[(&Path, &str)]) -> Result<HashMap<usize, String>> {
    let dir = tempfile::tempdir()?;
    let target = |index: usize| dir.path().join(format!("{index}.proto"));
    let mut left: BTreeSet<usize> = (0..files.len()).collect();
    for (index, (_, text)) in files.iter().enumerate() {
        std::fs::write(target(index), text)?;
    }
    for _ in 0..ROUNDS {
        if left.len() < 2 {
            break;
        }
        let output = run(
            &["format", "--write", "."].map(str::to_owned),
            None,
            Some(dir.path()),
            crate::child::Limits::per_batch(left.len()),
        )?;
        if output.status.success() {
            return left
                .into_iter()
                .map(|index| Ok((index, std::fs::read_to_string(target(index))?)))
                .collect();
        }
        let reason = String::from_utf8_lossy(&output.stderr);
        let broken: BTreeSet<usize> = reason.lines().filter_map(broken_file).collect();
        if broken.is_disjoint(&left) {
            bail!("{}", super::reason(&output));
        }
        for index in broken {
            _ = left.remove(&index);
            std::fs::remove_file(target(index))?;
        }
    }
    Ok(HashMap::new())
}

fn broken_file(line: &str) -> Option<usize> {
    let (name, _) = line.trim_start_matches("Failure: ").split_once(".proto:")?;
    name.parse().ok()
}

fn complete(text: &str, formatted: String) -> Result<String> {
    if let Some(word) = lost_word(text, &formatted) {
        bail!("buf format would drop `{word}`");
    }
    Ok(formatted)
}

fn lost_word<'text>(before: &'text str, after: &'text str) -> Option<&'text str> {
    let words = |text| str::split(text, |c: char| !c.is_alphanumeric() && c != '_');
    let mut kept: HashMap<&str, usize> = HashMap::new();
    for word in words(after) {
        *kept.entry(word).or_default() += 1;
    }
    words(before).filter(|word| !word.is_empty()).find(|word| {
        kept.get_mut(word)
            .and_then(|count| count.checked_sub(1).map(|left| *count = left))
            .is_none()
    })
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Module {
    dir: PathBuf,
    build_adds_imports: bool,
}

const BUILD_FILES: [&str; 4] = ["pom.xml", "build.gradle", "build.gradle.kts", "build.sbt"];

fn module(root: &Path, file: &Path) -> Module {
    let configured = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("buf.yaml").is_file() || dir.join("buf.work.yaml").is_file());
    Module {
        dir: configured.map_or_else(|| source_folder(root, file), Path::to_path_buf),
        build_adds_imports: configured.is_none() && has_build_file(root, file),
    }
}

fn has_build_file(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .any(|dir| BUILD_FILES.iter().any(|name| dir.join(name).is_file()))
}

fn source_folder(root: &Path, file: &Path) -> PathBuf {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| compile(r"(?m)^\s*package\s+([\w.]+)\s*;"));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let first = |pattern: &Regex| Some(pattern.captures(&text)?.get(1)?.as_str().to_owned());
    let dir = file.parent().unwrap_or(root);
    let below_package = first(&PACKAGE).and_then(|package| {
        let folders: PathBuf = package.split('.').collect();
        dir.ends_with(&folders)
            .then(|| dir.ancestors().nth(folders.components().count()))?
    });
    let below_source_set = dir.ancestors().find(|dir| {
        dir.ancestors()
            .nth(2)
            .is_some_and(|sources| sources.ends_with("src"))
    });
    let imports: Vec<&str> = imports(&text).collect();
    [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|dir| dir.starts_with(root))
        .max_by_key(|dir| {
            imports
                .iter()
                .filter(|import| dir.join(import).is_file())
                .count()
        })
        .unwrap_or(root)
        .to_path_buf()
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

#[derive(Deserialize)]
struct Annotation {
    path: String,
    start_line: usize,
    start_column: usize,
    end_line: usize,
    end_column: usize,
    #[serde(rename = "type")]
    kind: String,
    message: String,
}

const NO_TARGET: &str = "no .proto files were targeted";
const NO_IMPORT: &str = "imported file does not exist";

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut modules: BTreeMap<Module, Vec<String>> = BTreeMap::new();
    for file in files {
        modules
            .entry(module(root, file))
            .or_default()
            .push(crate::engine::relative(root, file));
    }
    let everything: BTreeSet<String> = modules.values().flatten().cloned().collect();
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(root, &module, &wanted, &everything)
    }) {
        let run = run.map_err(|_| anyhow!("buf lint panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

type Outcome<T> = std::result::Result<T, String>;

fn local(dir: &Path, path: &Path) -> String {
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            _ = plain.pop();
        } else {
            plain.push(part);
        }
    }
    crate::engine::relative(dir, &plain)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Workspace {
    directories: Vec<PathBuf>,
    modules: Vec<WorkspaceModule>,
    build: Build,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Build {
    roots: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct WorkspaceModule {
    path: Option<PathBuf>,
}

fn import_roots(root: &Path, dir: &Path) -> Vec<PathBuf> {
    dir.ancestors()
        .take_while(|above| above.starts_with(root))
        .flat_map(|above| ["buf.yaml", "buf.work.yaml"].map(|name| (above, above.join(name))))
        .filter_map(|(above, config)| {
            let text = std::fs::read_to_string(config).ok()?;
            let workspace: Workspace = serde_yaml_ng::from_str(&text).ok()?;
            let modules = workspace
                .modules
                .into_iter()
                .filter_map(|module| module.path);
            let folders = workspace
                .directories
                .into_iter()
                .chain(workspace.build.roots)
                .chain(modules);
            Some(folders.map(|folder| above.join(folder)).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}

fn annotate(dir: &Path, only: &[String], files: usize) -> Result<Outcome<Vec<Annotation>>> {
    let mut args = vec!["lint".to_owned(), "--error-format=json".to_owned()];
    args.extend(only.iter().map(|file| format!("--path={file}")));
    let run = run(
        &args,
        None,
        Some(dir),
        crate::child::Limits::per_file(files),
    );
    let output = match run {
        Ok(output) => output,
        Err(error) => return Ok(Err(error.downcast::<crate::child::Stopped>()?.to_string())),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() && stdout.trim().is_empty() {
        let reason = super::reason(&output);
        if !only.is_empty() && reason.contains(NO_TARGET) {
            return Ok(Ok(Vec::new()));
        }
        return Ok(Err(reason));
    }
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut found: Annotation =
                serde_json::from_str(line).context("buf printed invalid JSON")?;
            found.path = local(dir, &dir.join(&found.path));
            Ok(found)
        })
        .collect::<Result<_>>()
        .map(Ok)
}

fn needs_an_import(message: &str) -> bool {
    [NO_IMPORT, "mismatched types"].contains(&message)
        || message.starts_with("cannot find ")
        || message.starts_with("expected ")
}

fn names_a_type(message: &str) -> bool {
    message
        .strip_prefix("cannot find `")
        .and_then(|rest| rest.strip_suffix("` in this scope"))
        .is_some_and(|name| name.chars().any(char::is_lowercase))
}

#[derive(Default)]
struct LeftToTheBuild {
    without_an_import: BTreeSet<String>,
    options: BTreeSet<String>,
    types: BTreeSet<String>,
}

impl LeftToTheBuild {
    fn holds(&self, annotation: &Annotation) -> bool {
        let files = if names_a_type(&annotation.message) {
            &self.types
        } else {
            &self.options
        };
        annotation.kind == "COMPILE"
            && needs_an_import(&annotation.message)
            && (self.without_an_import.contains(&annotation.path)
                || files.contains(&annotation.path))
    }
}

fn broken_files(annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.kind == "COMPILE")
        .map(|found| found.path.clone())
        .collect()
}

fn without_an_import(annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.message == NO_IMPORT)
        .map(|found| found.path.clone())
        .collect()
}

fn without_a_public_import(dir: &Path, annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.message == NO_IMPORT)
        .filter(|found| {
            let text = std::fs::read_to_string(dir.join(&found.path)).unwrap_or_default();
            let lines: Vec<&str> = text
                .lines()
                .skip(found.start_line.saturating_sub(1))
                .take((found.end_line + 1).saturating_sub(found.start_line))
                .collect();
            let lines = lines.join("\n");
            all_imports(&lines).any(|(_, is_public)| is_public)
        })
        .map(|found| found.path.clone())
        .collect()
}

fn imports(text: &str) -> impl Iterator<Item = &str> {
    all_imports(text).map(|(import, _)| import)
}

fn all_imports(text: &str) -> impl Iterator<Item = (&str, bool)> {
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        compile(
            r#"(?s)//[^\n]*|/\*.*?\*/|\bimport\s*(?:(public|weak|option)\s*)?["']([^"'\n]+)["']|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#,
        )
    });
    IMPORT.captures_iter(text).filter_map(|import| {
        let is_public = import.get(1).is_some_and(|word| word.as_str() == "public");
        Some((import.get(2)?.as_str(), is_public))
    })
}

struct Imports<'a> {
    dir: &'a Path,
    roots: &'a [PathBuf],
    broken: &'a BTreeSet<String>,
    known: HashMap<PathBuf, Option<String>>,
}

impl Imports<'_> {
    fn find(&self, file: &Path, import: &str) -> Option<PathBuf> {
        std::iter::once(self.dir)
            .chain(self.roots.iter().map(PathBuf::as_path))
            .chain(
                file.ancestors()
                    .skip(1)
                    .take_while(|folder| folder.starts_with(self.dir)),
            )
            .map(|folder| folder.join(import))
            .find(|imported| imported.is_file())
    }

    fn sees_a_missing_file(&self, file: &Path, unseen: &BTreeSet<String>) -> bool {
        let read = |file: &Path| std::fs::read_to_string(file).unwrap_or_default();
        let mut left: Vec<PathBuf> = imports(&read(file))
            .filter_map(|import| self.find(file, import))
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(file) = left.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            if unseen.contains(&local(self.dir, &file)) {
                return true;
            }
            left.extend(
                all_imports(&read(&file))
                    .filter(|(_, is_public)| *is_public)
                    .filter_map(|(import, _)| self.find(&file, import)),
            );
        }
        false
    }

    fn broken(&mut self, file: &Path) -> Option<String> {
        if let Some(found) = self.known.get(file) {
            return found.clone();
        }
        drop(self.known.insert(file.to_path_buf(), None));
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let found = imports(&text).find_map(|import| {
            let imported = self.find(file, import)?;
            let name = local(self.dir, &imported);
            if self.broken.contains(&name) {
                Some(name)
            } else {
                self.broken(&imported)
            }
        });
        drop(self.known.insert(file.to_path_buf(), found.clone()));
        found
    }
}

type Unread = BTreeMap<String, String>;

fn blocked(dir: &Path, files: &[String]) -> Result<Outcome<Unread>> {
    let found = match annotate(dir, files, files.len())? {
        Ok(found) => found,
        Err(reason) => return Ok(Err(reason)),
    };
    let Some(cause) = broken_files(&found).pop_first() else {
        return Ok(Ok(Unread::new()));
    };
    if let [file] = files {
        return Ok(Ok(Unread::from([(file.clone(), cause)])));
    }
    let mut unread = Unread::new();
    for half in files.chunks(files.len().div_ceil(2)) {
        match blocked(dir, half)? {
            Ok(more) => unread.extend(more),
            Err(reason) => return Ok(Err(reason)),
        }
    }
    if unread.is_empty() {
        unread.extend(files.iter().map(|file| (file.clone(), cause.clone())));
    }
    Ok(Ok(unread))
}

fn annotate_rest(
    dir: &Path,
    roots: &[PathBuf],
    files: &[String],
    annotations: &mut Vec<Annotation>,
    unread: &mut Unread,
) -> Result<Outcome<()>> {
    loop {
        let broken = broken_files(annotations);
        let mut imports = Imports {
            dir,
            roots,
            broken: &broken,
            known: HashMap::new(),
        };
        let mut rest = Vec::new();
        for file in files {
            if broken.contains(file) || unread.contains_key(file) {
                continue;
            }
            match imports.broken(&dir.join(file)) {
                Some(cause) => drop(unread.insert(file.clone(), cause)),
                None => rest.push(file.clone()),
            }
        }
        if rest.is_empty() {
            return Ok(Ok(()));
        }
        let mut found = match annotate(dir, &rest, rest.len())? {
            Ok(found) => found,
            Err(reason) => return Ok(Err(reason)),
        };
        let failed = broken_files(&found);
        if failed.is_empty() {
            annotations.extend(found);
            return Ok(Ok(()));
        }
        if failed.is_subset(&broken) {
            match blocked(dir, &rest)? {
                Ok(more) => unread.extend(more),
                Err(reason) => return Ok(Err(reason)),
            }
        } else {
            found.retain(|found| !broken.contains(&found.path));
            annotations.extend(found);
        }
    }
}

fn left_to_the_build(
    dir: &Path,
    roots: &[PathBuf],
    annotations: &[Annotation],
    files: &[String],
    unread: &mut Unread,
) -> LeftToTheBuild {
    let missing = without_an_import(annotations);
    let mut imports = Imports {
        dir,
        roots,
        broken: &missing,
        known: HashMap::new(),
    };
    let unseen = without_a_public_import(dir, annotations);
    let mut left = LeftToTheBuild::default();
    for file in broken_files(annotations).difference(&missing) {
        let path = dir.join(file);
        let Some(cause) = imports.broken(&path) else {
            continue;
        };
        _ = left.options.insert(file.clone());
        if imports.sees_a_missing_file(&path, &unseen) {
            _ = left.types.insert(file.clone());
        }
        let is_left = annotations
            .iter()
            .any(|found| found.path == *file && left.holds(found));
        if is_left && files.contains(file) {
            drop(unread.insert(file.clone(), cause));
        }
    }
    left.without_an_import = missing;
    left
}

fn lint_module(
    root: &Path,
    module: &Module,
    wanted: &[String],
    everything: &BTreeSet<String>,
) -> Result<Linted> {
    let Module {
        dir,
        build_adds_imports,
    } = module;
    let mut linted = Linted::default();
    let folder = Some(crate::engine::relative(root, dir))
        .filter(|folder| !folder.is_empty())
        .unwrap_or_else(|| "the project".to_owned());
    let failure = |path: String, reason: String| FileFailure {
        tool: "buf",
        path,
        reason,
        is_excused: false,
    };
    let mut annotations = match annotate(dir, &[], wanted.len())? {
        Ok(annotations) => annotations,
        Err(reason) => {
            linted.failed.push(failure(folder, reason));
            return Ok(linted);
        }
    };
    let mut left = LeftToTheBuild::default();
    if !broken_files(&annotations).is_empty() {
        let files: Vec<String> = wanted
            .iter()
            .map(|file| crate::engine::relative(dir, &root.join(file)))
            .collect();
        let roots = import_roots(root, dir);
        let mut unread = Unread::new();
        if let Err(reason) = annotate_rest(dir, &roots, &files, &mut annotations, &mut unread)? {
            linted.failed.push(failure(folder.clone(), reason));
        }
        if *build_adds_imports {
            left = left_to_the_build(dir, &roots, &annotations, &files, &mut unread);
        }
        for (file, cause) in unread {
            let needed = crate::engine::relative(root, &dir.join(&cause));
            let errors = annotations
                .iter()
                .filter(|found| found.path == cause && found.kind == "COMPILE");
            let is_built = errors.clone().all(|error| left.holds(error));
            let Some(error) = errors.min_by_key(|error| left.holds(error)) else {
                continue;
            };
            linted.failed.push(FileFailure {
                is_excused: is_built || everything.contains(&needed),
                ..failure(
                    crate::engine::relative(root, &dir.join(file)),
                    format!(
                        "it needs {needed}, which has an error in line {}: {}",
                        error.start_line, error.message
                    ),
                )
            });
        }
    }
    let mut unresolved: BTreeMap<&str, usize> = BTreeMap::new();
    for annotation in annotations
        .iter()
        .filter(|found| found.message == NO_IMPORT)
    {
        if *build_adds_imports {
            _ = unresolved
                .entry(&annotation.path)
                .or_insert(annotation.start_line);
        }
    }
    for annotation in &annotations {
        let path = crate::engine::relative(root, &dir.join(&annotation.path));
        if !wanted.contains(&path) || left.holds(annotation) {
            continue;
        }
        linted.found.push(Found {
            rule: format!("buf/{}", annotation.kind),
            severity: Severity::Error,
            path,
            line: annotation.start_line.max(1),
            column: annotation.start_column.max(1),
            end_line: annotation.end_line.max(1),
            end_column: annotation.end_column.max(1),
            message: annotation.message.clone(),
            fixes: Vec::new(),
        });
    }
    for (path, line) in unresolved {
        let path = crate::engine::relative(root, &dir.join(path));
        if wanted.contains(&path) {
            linted.failed.push(FileFailure {
                is_excused: true,
                ..failure(
                    path,
                    format!("line {line} imports a file that is not in {folder}"),
                )
            });
        }
    }
    Ok(linted)
}
