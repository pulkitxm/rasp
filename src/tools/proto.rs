use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use anyhow::{Result, anyhow, bail};
use rasp_infra::buf::{self, Disk, Inputs, Memory};
use regex::Regex;
use serde::Deserialize;

use super::infra::{Official, note, within};
use super::lint_cache::Linted;
use super::proto_base::{self, Base};
use super::{FileFailure, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProtobufLint {
    #[serde(default)]
    skip_plugins: bool,
    #[serde(default)]
    against: Option<String>,
}

impl ProtobufLint {
    pub(crate) fn against(&self) -> Option<&str> {
        self.against.as_deref()
    }
}

const NAME: &str = "buf";
const WHOLE: &str = "the project";
const NO_FILE: &str = ".proto";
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
    is_configured: bool,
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
    let guess = || {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        source_folder(root, file, &text, &Path::is_file)
    };
    Module {
        dir: configured.map_or_else(guess, PathBuf::clone),
        is_configured: configured.is_some(),
        build_adds_imports: configured.is_none() && has_build_file(root, file),
    }
}

fn has_build_file(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .any(|dir| BUILD_FILES.iter().any(|name| dir.join(name).is_file()))
}

fn source_folder(root: &Path, file: &Path, text: &str, is_file: &dyn Fn(&Path) -> bool) -> PathBuf {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| compile(r"(?m)^\s*package\s+([\w.]+)\s*;"));
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^\s*import\s+(?:public\s+|weak\s+)?["']([^"']+)["']"#));
    let first = |pattern: &Regex| Some(pattern.captures(text)?.get(1)?.as_str().to_owned());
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
        .captures_iter(text)
        .filter_map(|import| Some(import.get(1)?.as_str()))
        .collect();
    [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|dir| dir.starts_with(root))
        .max_by_key(|dir| {
            imports
                .iter()
                .filter(|import| is_file(&dir.join(import)))
                .count()
        })
        .unwrap_or(root)
        .to_path_buf()
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

#[derive(Default)]
struct Chosen {
    here: BTreeSet<String>,
    gone: BTreeSet<String>,
}

type Modules = BTreeMap<Module, Chosen>;

fn modules(root: &Path, files: &[PathBuf], base: Option<&Base>) -> Modules {
    let mut modules = Modules::new();
    let disk = Disk::new(root);
    let mut inputs = Inputs::new(&disk);
    let mut folders: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    let mut gone = Vec::new();
    for file in files {
        let path = crate::engine::relative(root, file);
        let dir = file.parent().unwrap_or(root);
        let folder = folders
            .entry(dir)
            .or_insert_with(|| configured(&mut inputs, root, dir));
        if base.is_some() && is_gone(file) {
            gone.push((path, file, folder.clone()));
            continue;
        }
        let chosen = modules.entry(module(root, file, folder.as_ref()));
        _ = chosen.or_default().here.insert(path);
    }
    let Some(base) = base else { return modules };
    let mut old_inputs = Inputs::new(base.all());
    for (path, file, folder) in gone
        .into_iter()
        .filter(|(path, _, _)| base.gone.contains(path))
    {
        let around = || {
            let around = modules
                .keys()
                .filter(|module| file.starts_with(&module.dir));
            around.max_by_key(|module| module.dir.components().count())
        };
        let module = match (folder, around()) {
            (Some(dir), _) => Module {
                dir,
                is_configured: true,
                build_adds_imports: false,
            },
            (None, Some(module)) => module.clone(),
            (None, None) => old_module(root, file, &path, base, &mut old_inputs),
        };
        _ = modules.entry(module).or_default().gone.insert(path);
    }
    modules
}

fn old_module(
    root: &Path,
    file: &Path,
    path: &str,
    base: &Base,
    inputs: &mut Inputs<'_, Memory>,
) -> Module {
    let parent = path.rsplit_once('/').map_or(".", |(parent, _)| parent);
    let is_file = |file: &Path| base.has(&crate::engine::relative(root, file));
    let input = inputs.of(parent);
    Module {
        is_configured: input.is_some(),
        build_adds_imports: input.is_none() && has_build_file(root, file),
        dir: match input.as_deref() {
            Some(".") => root.to_path_buf(),
            Some(input) => root.join(input),
            None => source_folder(root, file, &base.text(path), &is_file),
        },
    }
}

pub(crate) fn is_gone(file: &Path) -> bool {
    file.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_proto)
        && !file.is_file()
}

pub(crate) fn gone(
    root: &Path,
    options: &ProtobufLint,
    targets: &[PathBuf],
    vendored: bool,
) -> Vec<PathBuf> {
    let Some(reference) = options.against() else {
        return Vec::new();
    };
    let folders = targets.iter().filter(|target| target.is_dir());
    let folders: Vec<PathBuf> = folders
        .filter_map(|folder| folder.canonicalize().ok())
        .collect();
    if folders.is_empty() {
        return Vec::new();
    }
    let Ok(base) = &*proto_base::base(root, reference) else {
        return vec![root.join(NO_FILE)];
    };
    let is_chosen = |file: &PathBuf| {
        folders.iter().any(|folder| {
            let mut between = file.ancestors().skip(1).take_while(|dir| *dir != folder);
            file.starts_with(folder) && (vendored || !between.any(crate::engine::is_vendored))
        })
    };
    let gone = base.gone.iter().map(|path| root.join(path));
    gone.filter(is_chosen).collect()
}

pub(crate) fn compared_commit(dir: &Path) -> Option<Result<String>> {
    let loaded = crate::config::load(dir, None).ok()?;
    let reference = loaded.config.lint.protobuf.against()?;
    Some(proto_base::commit(&loaded.root, reference))
}

struct Task<'t> {
    module: &'t Module,
    chosen: &'t Chosen,
    base: Option<(&'t str, &'t Base)>,
    owners: &'t HashMap<&'t str, &'t Module>,
}

fn root_of(files: &[&PathBuf]) -> Option<PathBuf> {
    let first = files.first()?.parent()?;
    let has = |dir: &&Path, names: &[&str]| names.iter().any(|name| dir.join(name).exists());
    let configs = ["buf.work.yaml", "buf.yaml"];
    let shared = first
        .ancestors()
        .find(|dir| files.iter().all(|file| file.starts_with(dir)))?;
    let found = shared
        .ancestors()
        .find(|dir| has(dir, &[".git"]))
        .or_else(|| shared.ancestors().filter(|dir| has(dir, &configs)).last());
    Some(found.unwrap_or(shared).to_path_buf())
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &ProtobufLint) -> Result<Linted> {
    let is_outside =
        |file: &&PathBuf| Path::new(&crate::engine::relative(root, file)).is_absolute();
    let outside: Vec<&PathBuf> = files.iter().filter(is_outside).collect();
    let Some(other) = root_of(&outside) else {
        return lint_in(root, files, options);
    };
    let inside: Vec<PathBuf> = files
        .iter()
        .filter(|file| !is_outside(file))
        .cloned()
        .collect();
    let outside: Vec<PathBuf> = outside.into_iter().cloned().collect();
    let mut linted = lint_in(&other, &outside, options)?;
    let found = linted.found.iter_mut().map(|found| &mut found.path);
    let failed = linted.failed.iter_mut().chain(&mut linted.lost);
    for path in found.chain(failed.map(|failure| &mut failure.path)) {
        if path != WHOLE {
            *path = crate::engine::relative(root, &other.join(&*path));
        }
    }
    if !inside.is_empty() {
        let more = lint_in(root, &inside, options)?;
        linted.found.extend(more.found);
        linted.failed.extend(more.failed);
        linted.lost.extend(more.lost);
    }
    Ok(linted)
}

fn lint_in(root: &Path, files: &[PathBuf], options: &ProtobufLint) -> Result<Linted> {
    let mut linted = Linted::default();
    let read = options
        .against()
        .map(|reference| (reference, proto_base::base(root, reference)));
    let base = match read.as_ref().map(|(name, base)| (*name, base.as_ref())) {
        Some((name, Ok(base))) => Some((name, base)),
        Some((name, Err(reason))) => {
            linted.lost.push(lost(
                WHOLE.to_owned(),
                format!("it cannot be compared with `{name}`: {reason}"),
            ));
            None
        }
        None => None,
    };
    let known: Vec<PathBuf> = match &read {
        Some((_, base)) if base.is_err() => {
            let files = files.iter().filter(|file| !is_gone(file));
            files.cloned().collect()
        }
        _ => files.to_vec(),
    };
    if let Some((name, base)) = base
        && !base.has_protos()
    {
        note(format!(
            "`{name}` has no .proto files in this folder, so no change is reported"
        ));
    }
    let split = || modules(root, &known, base.map(|(_, base)| base));
    let modules = match within(NAME, Limits::per_file(1), split) {
        Ok(modules) => modules,
        Err(over) => {
            linted.lost.push(lost(over.path, over.reason));
            return Ok(linted);
        }
    };
    let shown = Arc::new(shown(root, &modules));
    let owners: HashMap<&str, &Module> = modules
        .iter()
        .flat_map(|(module, chosen)| {
            let paths = chosen.here.iter().chain(&chosen.gone);
            paths.map(move |path| (path.as_str(), module))
        })
        .collect();
    let tasks: Vec<Task<'_>> = modules
        .iter()
        .map(|(module, chosen)| Task {
            module,
            chosen,
            base: base.filter(|(_, base)| base.has_protos()),
            owners: &owners,
        })
        .collect();
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut plugins = false;
    for run in super::run_bounded(tasks, cores, |task| {
        lint_module(root, &task, &shown, options)
    }) {
        let run = run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.failed.extend(run.linted.failed);
        linted.lost.extend(run.linted.lost);
        plugins |= run.plugins;
    }
    if !plugins {
        BUF.unused("rasp runs the rules of buf itself, and no buf.yaml has plugins or policies");
    }
    Ok(linted)
}

fn shown(root: &Path, modules: &Modules) -> HashSet<String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for module in modules.keys().filter(|module| module.dir.is_dir()) {
        if !roots.iter().any(|known| module.dir.starts_with(known)) {
            roots.push(module.dir.clone());
        }
    }
    let here = modules.values().flat_map(|chosen| &chosen.here);
    super::walk(&roots)
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_proto)
        })
        .map(|path| crate::engine::relative(root, &path))
        .chain(here.cloned())
        .collect()
}

const fn lost(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: NAME,
        path,
        reason,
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

fn found(rule: String, finding: buf::Finding, path: String) -> Found {
    let range = finding.range;
    Found {
        rule,
        severity: Severity::Error,
        path,
        line: range.start_line.max(1),
        column: range.start_column.max(1),
        end_line: range.end_line.max(1),
        end_column: range.end_column.max(1),
        message: finding.message,
        fixes: Vec::new(),
    }
}

fn note_changes(elsewhere: &[Found], name: &str) {
    if let [first, ..] = elsewhere {
        let (changes, are) = match elsewhere.len() {
            1 => ("1 change".to_owned(), "is"),
            count => (format!("{count} changes"), "are"),
        };
        note(format!(
            "{changes} since `{name}` that break others {are} in files that were not chosen, the first in {}:{} ({})",
            first.path, first.line, first.rule
        ));
    }
}

fn changes(task: &Task<'_>, name: &str, report: buf::Report) -> Vec<Found> {
    let (mut output, mut elsewhere) = (Vec::new(), Vec::new());
    for mut finding in report.findings {
        let rule = format!("buf/{}", finding.rule);
        if finding.path.is_empty() {
            let path = std::mem::take(&mut finding.against);
            match task.owners.get(path.as_str()) {
                Some(owner) if *owner == task.module => output.push(found(rule, finding, path)),
                Some(_) => {}
                None => elsewhere.push(found(rule, finding, path)),
            }
            continue;
        }
        let path = std::mem::take(&mut finding.path);
        if task.chosen.here.contains(&path) {
            output.push(found(rule, finding, path));
        } else if !task.owners.contains_key(path.as_str()) {
            elsewhere.push(found(rule, finding, path));
        }
    }
    note_changes(&elsewhere, name);
    output
}

fn add_changes(
    task: &Task<'_>,
    folder: &str,
    name: &str,
    compared: Result<buf::Report, String>,
    linted: &mut Linted,
) {
    let report = match compared {
        Ok(report) => report,
        Err(reason) => {
            let hint = if task.module.is_configured {
                ""
            } else {
                ". A buf.yaml tells where its imports start"
            };
            let reason = format!("it cannot be compared with `{name}`: {reason}{hint}");
            linted.lost.push(lost(folder.to_owned(), reason));
            return;
        }
    };
    for notice in &report.notices {
        note(format!("{}: {}", notice.path, notice.message));
    }
    if let [config, ..] = &report.plugins[..] {
        note(format!(
            "the plugins and policies in {config} were not asked for changes since `{name}`"
        ));
    }
    linted.found.extend(changes(task, name, report));
}

fn ask_plugins(
    root: &Path,
    task: &Task<'_>,
    config: &str,
    options: &ProtobufLint,
    linted: &mut Linted,
) {
    if options.skip_plugins {
        note(format!(
            "the plugins and policies in {config} did not run, because `skip_plugins` is set"
        ));
        return;
    }
    let wanted = &task.chosen.here;
    let limits = Limits::per_file(wanted.len());
    let outcome = BUF.find().map_or_else(
        || {
            Err(anyhow!(
                "its plugins and policies did not run, because rasp does not have them and buf is not installed. Install buf or set RASP_BUF, or accept this with `skip_plugins = true` under `[lint.protobuf]` in rasp.toml"
            ))
        },
        |binary| official(root, &task.module.dir, &binary, limits),
    );
    match outcome {
        Ok(found) => {
            let found = found.into_iter();
            linted
                .found
                .extend(found.filter(|found| wanted.contains(&found.path)));
        }
        Err(error) => linted
            .lost
            .push(lost(config.to_owned(), format!("{error:#}"))),
    }
}

fn lint_module(
    root: &Path,
    task: &Task<'_>,
    shown: &Arc<HashSet<String>>,
    options: &ProtobufLint,
) -> Run {
    let (module, wanted) = (task.module, &task.chosen.here);
    let folder = crate::engine::relative(root, &module.dir);
    let (input, folder) = if folder.is_empty() {
        (".", WHOLE)
    } else {
        (folder.as_str(), folder.as_str())
    };
    let mut run = Run::default();
    let visible = Arc::clone(shown);
    let disk = Disk::new(root).showing(move |path, is_dir| is_dir || visible.contains(path));
    let work = || match task.base {
        Some((_, base)) => {
            let both = buf::lint_against(&disk, &base.files(shown), input);
            (both.lint, Some(both.breaking))
        }
        None => (buf::lint(&disk, input), None),
    };
    let (report, compared) = match within(NAME, Limits::per_file(1), work) {
        Ok(both) => both,
        Err(over) => {
            let path = Some(over.path).filter(|path| !path.is_empty());
            let path = path.unwrap_or_else(|| folder.to_owned());
            run.linted.lost.push(lost(path, over.reason));
            return run;
        }
    };
    let is_compared = matches!(compared, Some(Ok(_)));
    if let (Some((name, _)), Some(compared)) = (task.base, compared) {
        add_changes(task, folder, name, compared, &mut run.linted);
    }
    let report = match report {
        Ok(report) => report,
        Err(_) if is_compared && wanted.is_empty() => return run,
        Err(reason) => {
            run.linted.lost.push(lost(folder.to_owned(), reason));
            return run;
        }
    };
    for notice in &report.notices {
        note(format!("{}: {}", notice.path, notice.message));
    }
    note_outside(wanted, &report.checked, folder);
    let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
    for finding in &report.findings {
        if module.build_adds_imports && finding.message == buf::MISSING_IMPORT {
            _ = unresolved
                .entry(finding.path.clone())
                .or_insert(finding.range.start_line);
        }
    }
    for finding in report.findings {
        if wanted.contains(&finding.path) && !unresolved.contains_key(&finding.path) {
            let (rule, path) = (format!("buf/{}", finding.rule), finding.path.clone());
            run.linted.found.push(found(rule, finding, path));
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
        if unresolved.contains_key(&unchecked.cause) {
            run.linted.failed.push(failure);
        } else if wanted.contains(&unchecked.cause) {
            *waiting.entry(unchecked.cause).or_default() += 1;
        } else {
            run.linted.lost.push(failure);
        }
    }
    waiting.into_iter().for_each(note_waiting);
    run.linted.failed.extend(
        unresolved
            .into_iter()
            .filter(|(path, _)| wanted.contains(path))
            .map(|(path, line)| {
                lost(
                    path,
                    format!("line {line} imports a file that is not in {folder}"),
                )
            }),
    );
    if let [config, ..] = &report.plugins[..] {
        run.plugins = true;
        ask_plugins(root, task, config, options, &mut run.linted);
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

fn official(root: &Path, dir: &Path, binary: &Path, limits: Limits) -> Result<Vec<Found>> {
    let args = ["lint".to_owned(), "--error-format=json".to_owned()];
    let output = BUF.run(binary, &args, dir, limits)?;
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
