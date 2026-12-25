mod provided;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use anyhow::{Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rasp_infra::buf::{self, Disk, Finding, Inputs, Report};
use regex::Regex;
use serde::Deserialize;

use self::provided::Provided;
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
    build_adds_imports: bool,
}

const BUILD_FILES: [&str; 4] = ["pom.xml", "build.gradle", "build.gradle.kts", "build.sbt"];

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
                failed: vec![lost(over.path, over.reason)],
                ..Linted::default()
            });
        }
    };
    let shown = Arc::new(shown(root, &modules));
    let everything: BTreeSet<String> = modules.values().flatten().cloned().collect();
    let scope = Scope {
        root,
        shown,
        everything,
        options,
    };
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    let mut plugins = false;
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        scope.lint(&module, &wanted)
    }) {
        let run = run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.failed.extend(run.linted.failed);
        plugins |= run.plugins;
    }
    if !plugins {
        BUF.unused("rasp runs the rules of buf itself, and no buf.yaml has plugins or policies");
    }
    Ok(linted)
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
        is_excused: false,
    }
}

fn excused(failure: FileFailure) -> FileFailure {
    FileFailure {
        is_excused: true,
        ..failure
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

struct Scope<'a> {
    root: &'a Path,
    shown: Arc<HashSet<String>>,
    everything: BTreeSet<String>,
    options: &'a ProtobufLint,
}

impl Scope<'_> {
    fn lint(&self, module: &Module, wanted: &BTreeSet<String>) -> Run {
        let folder = crate::engine::relative(self.root, &module.dir);
        let (input, folder) = if folder.is_empty() {
            (".", "the project")
        } else {
            (folder.as_str(), folder.as_str())
        };
        let mut run = Run::default();
        let shown = Arc::clone(&self.shown);
        let disk = Disk::new(self.root).showing(move |path, is_dir| is_dir || shown.contains(path));
        let report = match within(NAME, Limits::per_file(1), || buf::lint(&disk, input)) {
            Ok(Ok(report)) => report,
            Ok(Err(reason)) => {
                run.linted.failed.push(lost(folder.to_owned(), reason));
                return run;
            }
            Err(over) => {
                let path = Some(over.path).filter(|path| !path.is_empty());
                let path = path.unwrap_or_else(|| folder.to_owned());
                run.linted.failed.push(lost(path, over.reason));
                return run;
            }
        };
        for notice in &report.notices {
            note(format!("{}: {}", notice.path, notice.message));
        }
        note_outside(wanted, &report.checked, folder);
        let provided = if module.build_adds_imports {
            Provided::by_the_build(self.root, &module.dir, &report.findings)
        } else {
            Provided::default()
        };
        self.unchecked(&report, &provided, wanted, &mut run.linted);
        run.linted.failed.extend(
            provided
                .missing
                .iter()
                .filter(|(path, _)| wanted.contains(*path))
                .map(|(path, line)| {
                    excused(lost(
                        path.clone(),
                        format!("line {line} imports a file that is not in {folder}"),
                    ))
                }),
        );
        for finding in report.findings {
            if wanted.contains(&finding.path) && !provided.holds(&finding) {
                run.linted.found.push(found(finding));
            }
        }
        if let Some(config) = report.plugins.first() {
            run.plugins = true;
            self.plugins(module, config, wanted, &mut run.linted);
        }
        run
    }

    fn unchecked(
        &self,
        report: &Report,
        provided: &Provided,
        wanted: &BTreeSet<String>,
        linted: &mut Linted,
    ) {
        for unchecked in &report.unchecked {
            if wanted.contains(&unchecked.path) && unchecked.path == unchecked.cause {
                let reason = format!("line {}: {}", unchecked.line, unchecked.message);
                linted.failed.push(lost(unchecked.path.clone(), reason));
            }
        }
        let needs = report
            .unchecked
            .iter()
            .filter(|unchecked| unchecked.path != unchecked.cause)
            .map(|unchecked| {
                let known = (unchecked.line, unchecked.message.as_str());
                (&unchecked.path, &unchecked.cause, Some(known))
            });
        let waiting = provided
            .waiting
            .iter()
            .map(|(path, cause)| (path, cause, None));
        for (path, cause, known) in needs.chain(waiting) {
            let errors = report
                .findings
                .iter()
                .filter(|found| found.path == *cause && found.rule == buf::COMPILE);
            let is_built = errors.clone().next().is_some()
                && errors.clone().all(|error| provided.holds(error));
            let error = errors
                .min_by_key(|error| provided.holds(error))
                .map(|error| (error.range.start_line, error.message.as_str()))
                .or(known);
            if let Some((line, message)) = error.filter(|_| wanted.contains(path)) {
                linted.failed.push(FileFailure {
                    is_excused: is_built || self.everything.contains(cause),
                    ..lost(
                        path.clone(),
                        format!("it needs {cause}, which has an error in line {line}: {message}"),
                    )
                });
            }
        }
    }

    fn plugins(
        &self,
        module: &Module,
        config: &str,
        wanted: &BTreeSet<String>,
        linted: &mut Linted,
    ) {
        if self.options.skip_plugins {
            note(format!(
                "the plugins and policies in {config} did not run, because `skip_plugins` is set"
            ));
            return;
        }
        let limits = Limits::per_file(wanted.len());
        let outcome = BUF.find().map_or_else(
            || {
                Err(anyhow!(
                    "its plugins and policies did not run, because rasp does not have them and buf is not installed. Install buf or set RASP_BUF, or accept this with `skip_plugins = true` under `[lint.protobuf]` in rasp.toml"
                ))
            },
            |binary| official(self.root, &module.dir, &binary, limits),
        );
        match outcome {
            Ok(found) => linted.found.extend(
                found
                    .into_iter()
                    .filter(|found| wanted.contains(&found.path)),
            ),
            Err(error) => linted
                .failed
                .push(lost(config.to_owned(), format!("{error:#}"))),
        }
    }
}

fn found(finding: Finding) -> Found {
    Found {
        rule: format!("buf/{}", finding.rule),
        severity: Severity::Error,
        path: finding.path,
        line: finding.range.start_line.max(1),
        column: finding.range.start_column.max(1),
        end_line: finding.range.end_line.max(1),
        end_column: finding.range.end_column.max(1),
        message: finding.message,
        fixes: Vec::new(),
    }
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
