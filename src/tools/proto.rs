use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};

use anyhow::{Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rasp_infra::buf::{self, Disk, Guess, Inputs, Reason, Unresolved};
use regex::Regex;
use serde::Deserialize;

use super::infra::{Official, note, within};
use super::lint_cache::Linted;
use super::managed::spare_cache;
use super::{FileFailure, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProtobufLint {
    #[serde(default)]
    skip_plugins: bool,
}

const NAME: &str = "buf";
const BUF: Official = Official {
    name: NAME,
    env: "RASP_BUF",
};

pub(crate) fn is_proto(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "proto")
}

pub(crate) fn format(text: &str) -> Result<String> {
    BUF.unused("rasp formats Protocol Buffers files itself");
    within(NAME, Limits::per_file(1), || {
        rasp_infra::proto::format(text)
    })
    .map_err(|over| anyhow!(over.reason))?
    .map_err(Into::into)
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Module {
    dir: PathBuf,
    is_guessed: bool,
}

const BUILD_FILES: [&str; 7] = [
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "build.sbt",
    "MODULE.bazel",
    "WORKSPACE",
    "WORKSPACE.bazel",
];

fn configured(inputs: &mut Inputs<'_, Disk>, root: &Path, dir: &Path) -> Option<PathBuf> {
    if !dir.starts_with(root) {
        return None;
    }
    let name = crate::engine::relative(root, dir);
    let input = inputs.of(if name.is_empty() { "." } else { &name })?;
    Some(if input == "." {
        root.to_path_buf()
    } else {
        root.join(input)
    })
}

fn module(root: &Path, file: &Path, configured: Option<&PathBuf>) -> Module {
    Module {
        dir: configured.map_or_else(|| source_folder(root, file), PathBuf::clone),
        is_guessed: configured.is_none(),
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
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^\s*import\s+(?:public\s+|weak\s+)?["']([^"']+)["']"#));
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
    let imports: Vec<&str> = IMPORT
        .captures_iter(&text)
        .filter_map(|import| Some(import.get(1)?.as_str()))
        .collect();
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

fn modules(root: &Path, files: &[PathBuf]) -> BTreeMap<Module, BTreeSet<String>> {
    let mut modules: BTreeMap<Module, BTreeSet<String>> = BTreeMap::new();
    let disk = Disk::new(root);
    let mut inputs = Inputs::new(&disk);
    let mut folders: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    for file in files {
        let dir = file.parent().unwrap_or(root);
        let folder = folders
            .entry(dir)
            .or_insert_with(|| configured(&mut inputs, root, dir));
        let wanted = modules
            .entry(module(root, file, folder.as_ref()))
            .or_default();
        _ = wanted.insert(crate::engine::relative(root, file));
    }
    modules
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &ProtobufLint) -> Result<Linted> {
    let modules = match within(NAME, Limits::per_file(1), || modules(root, files)) {
        Ok(modules) => modules,
        Err(over) => {
            return Ok(Linted {
                lost: vec![lost(over.path, over.reason)],
                ..Linted::default()
            });
        }
    };
    let shown = Arc::new(shown(root, &modules));
    let protos = Protos::new(root);
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    let mut plugins = false;
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(root, &module, &wanted, &shown, &protos, options)
    }) {
        let run = run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.lost.extend(run.linted.lost);
        plugins |= run.plugins;
    }
    if !plugins {
        BUF.unused("rasp runs the rules of buf itself, and no buf.yaml has plugins or policies");
    }
    Ok(linted)
}

struct Protos<'r> {
    root: &'r Path,
    by_name: OnceLock<BTreeMap<String, Vec<String>>>,
}

impl<'r> Protos<'r> {
    const fn new(root: &'r Path) -> Self {
        Self {
            root,
            by_name: OnceLock::new(),
        }
    }

    fn ending_with(&self, import: &str) -> Vec<String> {
        let by_name = self.by_name.get_or_init(|| {
            let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for path in super::walk(&[self.root.to_path_buf()]) {
                let name = path.file_name().and_then(|name| name.to_str());
                if let Some(name) = name.filter(|name| is_proto(name)) {
                    let path = crate::engine::relative(self.root, &path);
                    by_name.entry(name.to_owned()).or_default().push(path);
                }
            }
            for paths in by_name.values_mut() {
                paths.sort();
            }
            by_name
        });
        let name = import.rsplit('/').next().unwrap_or(import);
        let ends = |path: &&String| {
            path.strip_suffix(import)
                .is_some_and(|folder| folder.is_empty() || folder.ends_with('/'))
        };
        let found = by_name.get(name).into_iter().flatten();
        found.filter(ends).cloned().collect()
    }
}

const NAMED_CANDIDATES: usize = 3;

fn listed(paths: &[String]) -> String {
    let named: Vec<&str> = paths
        .iter()
        .take(NAMED_CANDIDATES)
        .map(String::as_str)
        .collect();
    let named = named.join(", ");
    match paths.len().saturating_sub(NAMED_CANDIDATES) {
        0 => named,
        others => format!("{named} and {others} more"),
    }
}

fn why_unresolved(import: &str, reason: &Reason) -> String {
    match reason {
        Reason::Absent => format!("imports {import}, which is not in the project"),
        Reason::Several(paths) => format!(
            "imports {import}, which could be any of {}; a buf.yaml says which",
            listed(paths)
        ),
        Reason::Misfit {
            candidate,
            path,
            line,
            message,
            others,
        } => {
            let more = match others {
                0 => String::new(),
                1 => " (and 1 more error)".to_owned(),
                count => format!(" (and {count} more errors)"),
            };
            format!(
                "imports {import}, which does not seem to be {candidate}: with it, line {line} of {path} has an error: {message}{more}"
            )
        }
        Reason::Untaken(candidate) => {
            format!("imports {import}, which may not be {candidate}, as nothing is taken from it")
        }
        Reason::Behind(behind) => format!(
            "imports {import}, and line {} of {}, which is behind it, {}",
            behind.line,
            behind.path,
            why_unresolved(&behind.import, &behind.reason)
        ),
    }
}

fn is_misfit(reason: &Reason) -> bool {
    match reason {
        Reason::Absent | Reason::Several(_) | Reason::Untaken(_) => false,
        Reason::Misfit { .. } => true,
        Reason::Behind(behind) => is_misfit(&behind.reason),
    }
}

fn note_unresolved(
    root: &Path,
    unresolved: &[Unresolved],
    wanted: &BTreeSet<String>,
) -> Vec<FileFailure> {
    let mut groups: BTreeMap<String, BTreeMap<&str, usize>> = BTreeMap::new();
    let mut misfits: BTreeMap<&str, String> = BTreeMap::new();
    for item in unresolved.iter().filter(|item| wanted.contains(&item.path)) {
        let why = why_unresolved(&item.import, &item.reason);
        if is_misfit(&item.reason) && !has_build_file(root, &root.join(&item.path)) {
            let line = item.line;
            _ = misfits
                .entry(&item.path)
                .and_modify(|reason| *reason = format!("{reason}; line {line} {why}"))
                .or_insert_with(|| format!("line {line} {why}"));
            continue;
        }
        let line = groups.entry(why).or_default().entry(&item.path);
        _ = line.or_insert(item.line);
    }
    for (why, files) in groups {
        let Some((path, line)) = files.first_key_value() else {
            continue;
        };
        let also = match files.len() {
            1 => String::new(),
            2 => " (1 more file does too)".to_owned(),
            count => format!(" ({} more files do too)", count - 1),
        };
        note(format!(
            "the names that {path} takes from an import are not checked: line {line} {why}{also}"
        ));
    }
    let misfits = misfits.into_iter();
    misfits
        .map(|(path, reason)| lost(path.to_owned(), reason))
        .collect()
}

fn shown(root: &Path, modules: &BTreeMap<Module, BTreeSet<String>>) -> HashSet<String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for module in modules.keys() {
        if !roots.iter().any(|known| module.dir.starts_with(known)) {
            roots.push(module.dir.clone());
        }
    }
    super::walk(&roots)
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_proto)
        })
        .map(|path| crate::engine::relative(root, &path))
        .chain(modules.values().flatten().cloned())
        .collect()
}

const fn lost(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: NAME,
        path,
        reason,
        stopped: false,
    }
}

#[derive(Default)]
struct Run {
    linted: Linted,
    plugins: bool,
}

fn note_outside(wanted: &BTreeSet<String>, checked: &BTreeSet<String>, folder: &str) {
    let outside: Vec<&String> = wanted.difference(checked).collect();
    if let [first, others @ ..] = &outside[..] {
        let more = match others.len() {
            0 => String::new(),
            count => format!(" and {count} more"),
        };
        note(format!(
            "buf does not lint {first}{more}: no module of {folder} holds them"
        ));
    }
}

fn note_waiting((cause, count): (String, usize)) {
    let files = if count == 1 {
        "file needs"
    } else {
        "files need"
    };
    note(format!(
        "{count} {files} {cause} and will be checked when its errors are fixed"
    ));
}

fn lint_module(
    root: &Path,
    module: &Module,
    wanted: &BTreeSet<String>,
    shown: &Arc<HashSet<String>>,
    protos: &Protos<'_>,
    options: &ProtobufLint,
) -> Run {
    let folder = crate::engine::relative(root, &module.dir);
    let (input, folder) = if folder.is_empty() {
        (".", "the project")
    } else {
        (folder.as_str(), folder.as_str())
    };
    let mut run = Run::default();
    let shown = Arc::clone(shown);
    let disk = Disk::new(root).showing(move |path, is_dir| is_dir || shown.contains(path));
    let limits = Limits::per_file(wanted.len());
    let checked = within(NAME, Limits::per_file(1), || {
        if module.is_guessed {
            let guess = Guess {
                build_adds_imports: &|path| has_build_file(root, &root.join(path)),
                ending_with: &|import| protos.ending_with(import),
            };
            buf::lint_guessing(&disk, input, &guess)
        } else {
            buf::lint(&disk, input)
        }
    });
    let report = match checked {
        Ok(Ok(report)) => report,
        Ok(Err(reason)) => {
            run.linted.lost.push(lost(folder.to_owned(), reason));
            return run;
        }
        Err(over) => {
            let path = Some(over.path).filter(|path| !path.is_empty());
            let path = path.unwrap_or_else(|| folder.to_owned());
            run.linted.lost.push(lost(path, over.reason));
            return run;
        }
    };
    for notice in &report.notices {
        note(format!("{}: {}", notice.path, notice.message));
    }
    note_outside(wanted, &report.checked, folder);
    let misfits = note_unresolved(root, &report.unresolved, wanted);
    run.linted.lost.extend(misfits);
    for finding in report.findings {
        if wanted.contains(&finding.path) {
            run.linted.found.push(Found {
                rule: format!("buf/{}", finding.rule),
                severity: Severity::Error,
                path: finding.path,
                line: finding.range.start_line.max(1),
                column: finding.range.start_column.max(1),
                end_line: finding.range.end_line.max(1),
                end_column: finding.range.end_column.max(1),
                message: finding.message,
                fixes: Vec::new(),
            });
        }
    }
    let mut waiting: BTreeMap<String, usize> = BTreeMap::new();
    for unchecked in report.unchecked {
        if !wanted.contains(&unchecked.path) {
            continue;
        }
        let (line, message) = (unchecked.line, &unchecked.message);
        if unchecked.path == unchecked.cause {
            let reason = format!("line {line}: {message}");
            run.linted.lost.push(lost(unchecked.path, reason));
            continue;
        }
        let failure = lost(
            unchecked.path,
            format!(
                "it needs {}, which has an error in line {line}: {message}",
                unchecked.cause
            ),
        );
        if wanted.contains(&unchecked.cause) {
            *waiting.entry(unchecked.cause).or_default() += 1;
        } else {
            run.linted.lost.push(failure);
        }
    }
    waiting.into_iter().for_each(note_waiting);
    for config in &report.plugins {
        run.plugins = true;
        if options.skip_plugins {
            note(format!(
                "the plugins and policies in {config} did not run, because `skip_plugins` is set"
            ));
            continue;
        }
        let outcome = BUF.find().map_or_else(
            || {
                Err(anyhow!(
                    "its plugins and policies did not run, because rasp does not have them and buf is not installed. Install buf or set RASP_BUF, or accept this with `skip_plugins = true` under `[lint.protobuf]` in rasp.toml"
                ))
            },
            |binary| official(root, &module.dir, &binary, limits),
        );
        match outcome {
            Ok(found) => run.linted.found.extend(
                found
                    .into_iter()
                    .filter(|found| wanted.contains(&found.path)),
            ),
            Err(error) => run
                .linted
                .lost
                .push(lost(config.clone(), format!("{error:#}"))),
        }
        break;
    }
    run
}

#[derive(Deserialize)]
struct Annotation {
    #[serde(default)]
    path: String,
    #[serde(default)]
    start_line: usize,
    #[serde(default)]
    start_column: usize,
    #[serde(default)]
    end_line: usize,
    #[serde(default)]
    end_column: usize,
    #[serde(rename = "type")]
    kind: String,
    message: String,
}

fn cache_dir() -> Option<PathBuf> {
    if std::env::var_os("BUF_CACHE_DIR").is_some_and(|dir| !dir.is_empty()) {
        return None;
    }
    let usual = etcetera::choose_base_strategy()
        .ok()
        .map(|base| base.cache_dir().join("buf"))
        .filter(|dir| dir.join("v3").is_dir() || writable(dir));
    let own = || {
        let results = crate::cache::base_dir(Path::new("."))?;
        let dir = std::path::absolute(results.parent()?.join(NAME)).ok()?;
        writable(&dir).then_some(dir)
    };
    usual
        .or_else(own)
        .or_else(|| spare_cache().map(Path::to_path_buf))
}

fn writable(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && tempfile::tempfile_in(dir).is_ok()
}

fn official(root: &Path, dir: &Path, binary: &Path, limits: Limits) -> Result<Vec<Found>> {
    let args = ["lint".to_owned(), "--error-format=json".to_owned()];
    let cache = cache_dir();
    let settings: Vec<(&str, &Path)> = cache
        .iter()
        .map(|dir| ("BUF_CACHE_DIR", dir.as_path()))
        .collect();
    let output = BUF.run(binary, &args, &settings, dir, limits)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if !output.status.success() && lines.is_empty() {
        bail!(
            "its plugins and policies did not run: {}",
            super::reason(&output)
        );
    }
    let mut found = Vec::new();
    for line in lines {
        let annotation: Annotation = serde_json::from_str(line)
            .map_err(|error| anyhow!("buf printed something that is not JSON: {error}"))?;
        if annotation.kind == buf::COMPILE {
            bail!(
                "its plugins and policies did not run, because {} has an error in line {}: {}",
                annotation.path,
                annotation.start_line,
                annotation.message
            );
        }
        if buf::has_rule(&annotation.kind) {
            continue;
        }
        found.push(Found {
            rule: format!("buf/{}", annotation.kind),
            severity: Severity::Error,
            path: crate::engine::relative(root, &dir.join(&annotation.path)),
            line: annotation.start_line.max(1),
            column: annotation.start_column.max(1),
            end_line: annotation.end_line.max(1),
            end_column: annotation.end_column.max(1),
            message: annotation.message,
            fixes: Vec::new(),
        });
    }
    Ok(found)
}
