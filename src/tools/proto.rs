use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Result, anyhow, bail};
use etcetera::BaseStrategy as _;
use rasp_infra::buf::{self, Disk, Inputs, Report};
use serde::Deserialize;

use super::infra::{Official, note, within};
use super::lint_cache::Linted;
use super::managed::spare_cache;
use super::proto_roots::{self, Group, Roots};
use super::{FileFailure, Found};
use crate::child::Limits;
use crate::diagnostic::Severity;
use crate::skipped::Skipped;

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
    configured: bool,
    build_adds_imports: bool,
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

fn module(root: &Path, roots: &Roots, file: &Path, configured: Option<&PathBuf>) -> Module {
    Module {
        dir: configured.map_or_else(|| source_folder(root, roots, file), PathBuf::clone),
        configured: configured.is_some(),
        build_adds_imports: configured.is_none() && has_build_file(root, file),
    }
}

fn has_build_file(root: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .any(|dir| BUILD_FILES.iter().any(|name| dir.join(name).is_file()))
}

fn source_folder(root: &Path, roots: &Roots, file: &Path) -> PathBuf {
    let source = roots.read(file);
    let dir = file.parent().unwrap_or(root);
    let below_package = source.package().and_then(|package| {
        let folders: PathBuf = package.split('.').collect();
        dir.ends_with(&folders)
            .then(|| dir.ancestors().nth(folders.components().count()))?
    });
    let below_source_set = dir.ancestors().find(|dir| {
        dir.ancestors()
            .nth(2)
            .is_some_and(|sources| sources.ends_with("src"))
    });
    let resolved = |folder: &Path| {
        source
            .imports
            .iter()
            .filter(|import| roots.holds(folder, &import.name))
            .count()
    };
    let best = [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|folder| folder.starts_with(root))
        .max_by_key(|folder| resolved(folder))
        .unwrap_or(root);
    if let Some(proven) = below_package.filter(|proven| *proven != best && proven.starts_with(root))
        && roots.imported_from(file).as_deref() == Some(proven)
    {
        return proven.to_path_buf();
    }
    if resolved(best) > 0 || below_package == Some(best) {
        return best.to_path_buf();
    }
    roots
        .imported_from(file)
        .unwrap_or_else(|| best.to_path_buf())
}

type Modules = BTreeMap<Module, BTreeSet<String>>;

fn modules<'file>(
    root: &Path,
    roots: &Roots,
    files: impl IntoIterator<Item = &'file PathBuf>,
) -> Modules {
    let mut modules = Modules::new();
    let disk = Disk::new(root);
    let mut inputs = Inputs::new(&disk);
    let mut folders: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    for file in files {
        let dir = file.parent().unwrap_or(root);
        let folder = folders
            .entry(dir)
            .or_insert_with(|| configured(&mut inputs, root, dir));
        let wanted = modules
            .entry(module(root, roots, file, folder.as_ref()))
            .or_default();
        _ = wanted.insert(crate::engine::relative(root, file));
    }
    modules
}

struct Project<'a> {
    root: &'a Path,
    roots: Roots,
    shown: Arc<HashSet<String>>,
    configured: BTreeSet<String>,
    whole: OnceLock<Modules>,
    options: &'a ProtobufLint,
}

impl Project<'_> {
    fn beside(&self, module: &Module, wanted: &BTreeSet<String>) -> BTreeSet<PathBuf> {
        let whole = || modules(self.root, &self.roots, self.roots.every());
        let whole = self.whole.get_or_init(whole).get(module);
        let mut files: BTreeSet<PathBuf> = wanted.iter().map(|path| self.root.join(path)).collect();
        let folders: BTreeSet<PathBuf> = files
            .iter()
            .filter_map(|file| file.parent().map(Path::to_path_buf))
            .collect();
        let in_a_folder = |file: &&PathBuf| file.parent().is_some_and(|dir| folders.contains(dir));
        files.extend(self.roots.every().filter(in_a_folder).cloned());
        files.extend(whole.into_iter().flatten().map(|path| self.root.join(path)));
        files
    }
}

fn project_of(file: &Path) -> Option<PathBuf> {
    let folders = || file.ancestors().skip(1);
    let is_project = |dir: &&Path| {
        let mut names = crate::config::FILE_NAMES.iter().chain(&[".git"]);
        names.any(|name| dir.join(name).exists())
    };
    let is_configured = |dir: &&Path| {
        let mut names = ["buf.work.yaml", "buf.yaml"].iter();
        names.any(|name| dir.join(name).is_file())
    };
    let project = folders().find(is_project);
    let project = project.or_else(|| folders().filter(is_configured).last());
    project.map(Path::to_path_buf)
}

fn above_package(file: &Path) -> Option<PathBuf> {
    let text = std::fs::read(file).unwrap_or_default();
    let source = super::proto_names::read(&String::from_utf8_lossy(&text));
    let dir = file.parent()?;
    let above = source.package().and_then(|package| {
        let parts: PathBuf = package.split('.').collect();
        dir.ends_with(&parts)
            .then(|| dir.ancestors().nth(parts.components().count()))?
    });
    Some(above.unwrap_or(dir).to_path_buf())
}

fn links_to(root: &Path, files: &HashSet<&PathBuf>) -> BTreeMap<PathBuf, Vec<PathBuf>> {
    let mut links: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for path in super::walk(&[root.to_path_buf()]) {
        if path.to_str().is_some_and(is_proto)
            && path.is_symlink()
            && let Ok(real) = dunce::canonicalize(&path)
            && files.contains(&real)
        {
            links.entry(real).or_default().push(path);
        }
    }
    links
}

fn by_home(root: &Path, files: &[PathBuf]) -> BTreeMap<PathBuf, Vec<PathBuf>> {
    let (outside, inside): (Vec<&PathBuf>, Vec<&PathBuf>) = files
        .iter()
        .partition(|file| Path::new(&crate::engine::relative(root, file)).is_absolute());
    let mut inside: Vec<PathBuf> = inside.into_iter().cloned().collect();
    let mut homes: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut loose: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut links = if outside.is_empty() {
        BTreeMap::new()
    } else {
        links_to(root, &outside.iter().copied().collect())
    };
    for file in outside {
        if let Some(links) = links.remove(file) {
            inside.extend(links);
            continue;
        }
        let (group, home) = project_of(file).map_or_else(
            || (&mut loose, above_package(file)),
            |home| (&mut homes, Some(home)),
        );
        let home = home.unwrap_or_else(|| root.to_path_buf());
        group.entry(home).or_default().push(file.clone());
    }
    if !inside.is_empty() {
        homes.entry(root.to_path_buf()).or_default().extend(inside);
    }
    let mut top: Option<PathBuf> = None;
    for (home, files) in loose {
        let home = top.filter(|top| home.starts_with(top)).unwrap_or(home);
        homes.entry(home.clone()).or_default().extend(files);
        top = Some(home);
    }
    homes
}

pub(crate) fn lint(root: &Path, files: &[PathBuf], options: &ProtobufLint) -> Result<Linted> {
    let mut linted = Linted::default();
    for (home, files) in by_home(root, files) {
        let mut more = lint_in(&home, &files, options)?;
        if home != root {
            let found = more.found.iter_mut().map(|found| &mut found.path);
            let failed = more.failed.iter_mut().map(|failure| &mut failure.path);
            let skipped = more.skipped.iter_mut().map(|skipped| &mut skipped.path);
            for path in found.chain(failed).chain(skipped).chain(&mut more.unlinted) {
                let whole = path == WHOLE;
                *path = crate::engine::relative(root, &home.join(if whole { "" } else { &**path }));
            }
        }
        linted.found.extend(more.found);
        linted.failed.extend(more.failed);
        linted.skipped.extend(more.skipped);
        linted.unlinted.extend(more.unlinted);
    }
    Ok(linted)
}

fn lint_in(root: &Path, files: &[PathBuf], options: &ProtobufLint) -> Result<Linted> {
    let roots = Roots::new(root);
    let modules = match within(NAME, Limits::per_file(1), || modules(root, &roots, files)) {
        Ok(modules) => modules,
        Err(over) => {
            return Ok(Linted {
                failed: vec![unread(over.path, over.reason)],
                ..Linted::default()
            });
        }
    };
    let project = Project {
        root,
        roots,
        shown: Arc::new(shown(root, &modules)),
        configured: modules
            .iter()
            .filter(|(module, _)| module.configured)
            .flat_map(|(_, files)| files.iter().cloned())
            .collect(),
        whole: OnceLock::new(),
        options,
    };
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    let mut plugins = false;
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(&project, &module, &wanted)
    }) {
        let run = run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))?;
        linted.found.extend(run.linted.found);
        linted.failed.extend(run.linted.failed);
        linted.skipped.extend(run.linted.skipped);
        linted.unlinted.extend(run.linted.unlinted);
        plugins |= run.plugins;
    }
    let waiting: Vec<&Skipped> = linted.skipped.iter().filter(|file| file.waits()).collect();
    if let [first, ..] = &waiting[..] {
        note(format!(
            "buf did not lint {}, for example {}, which is {}",
            crate::style::plural(waiting.len(), "file"),
            first.path,
            first.reason
        ));
    }
    if !plugins {
        BUF.unused("rasp runs the rules of buf itself, and no buf.yaml has plugins or policies");
    }
    Ok(linted)
}

fn shown(root: &Path, modules: &Modules) -> HashSet<String> {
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

const fn unread(path: String, reason: String) -> FileFailure {
    FileFailure {
        tool: NAME,
        path,
        reason,
    }
}

#[derive(Default)]
struct Run {
    linted: Linted,
    waiting: BTreeMap<String, usize>,
    plugins: bool,
}

const UNKNOWN: &str = "cannot find";
const CONFLICTS: [&str; 2] = ["declared multiple times", "used more than once"];

fn needs_the_project(report: &Report) -> bool {
    let errors = report.findings.iter();
    let errors = errors.filter(|found| found.rule == buf::COMPILE);
    let causes = report.unchecked.iter().map(|unchecked| &unchecked.message);
    errors
        .map(|found| &found.message)
        .chain(causes)
        .any(|message| {
            message == buf::MISSING_IMPORT || CONFLICTS.iter().any(|text| message.contains(text))
        })
}

fn found(path: String, finding: buf::Finding) -> Found {
    Found {
        rule: format!("buf/{}", finding.rule),
        severity: Severity::Error,
        path,
        line: finding.range.start_line.max(1),
        column: finding.range.start_column.max(1),
        end_line: finding.range.end_line.max(1),
        end_column: finding.range.end_column.max(1),
        message: finding.message,
        fixes: Vec::new(),
        has_fix: false,
    }
}

fn alone(file: &Path, target: &str) -> Result<Vec<buf::Finding>, String> {
    let text = rasp_write::read(file).map_err(|error| error.to_string())?;
    let shown = String::from_utf8_lossy(&text).into_owned();
    let mut memory = buf::Memory::default();
    memory.add(target.to_owned(), text);
    let report = within(NAME, Limits::per_file(1), || buf::lint(&memory, "."))
        .map_err(|over| over.reason)??;
    let certain = |finding: &buf::Finding| {
        finding.rule == buf::COMPILE && stands_without_imports(&finding.message, &shown)
    };
    Ok(report.findings.into_iter().filter(certain).collect())
}

impl Run {
    fn settle(
        &mut self,
        report: Report,
        wanted: &BTreeSet<String>,
        unsure: &BTreeSet<String>,
        reported: &BTreeSet<String>,
        real: impl Fn(String) -> String,
    ) {
        for mut finding in report.findings {
            let path = real(std::mem::take(&mut finding.path));
            if !wanted.contains(&path) || unsure.contains(&path) {
                continue;
            }
            self.linted.found.push(found(path, finding));
        }
        for unchecked in report.unchecked {
            let (path, cause) = (real(unchecked.path), real(unchecked.cause));
            if !wanted.contains(&path) || unsure.contains(&path) {
                continue;
            }
            let (line, message) = (unchecked.line, unchecked.message);
            if path == cause {
                let reason = format!("line {line}: {message}");
                self.linted.failed.push(unread(path, reason));
            } else if reported.contains(&cause) && !unsure.contains(&cause) {
                self.linted.skipped.push(Skipped::new(
                    &path,
                    format!("not reached, because it imports a file with an error ({cause})"),
                ));
                *self.waiting.entry(cause).or_default() += 1;
            } else {
                let reason =
                    format!("it needs {cause}, which has an error in line {line}: {message}");
                self.linted.failed.push(unread(path, reason));
            }
        }
    }

    fn lint_with_the_project(
        &mut self,
        project: &Project<'_>,
        module: &Module,
        wanted: &BTreeSet<String>,
    ) {
        let (root, roots) = (project.root, &project.roots);
        let mut targets = Vec::new();
        for file in project.beside(module, wanted) {
            let path = &crate::engine::relative(root, &file);
            let target = crate::engine::relative(&module.dir, &file);
            let adds = |file: &Path| module.build_adds_imports || has_build_file(root, file);
            let needs = match roots.needs(&module.dir, &target, adds) {
                Ok(needs) => needs,
                Err(missing) => {
                    if wanted.contains(path) {
                        let reason = missing.reason(root, &file);
                        if missing.is_nowhere() {
                            self.wait_for_the_build(&file, path, &target, &reason);
                        } else {
                            self.linted.failed.push(unread(path.clone(), reason));
                        }
                    }
                    continue;
                }
            };
            if let Some(copies) = needs.copies(roots) {
                if wanted.contains(path) {
                    let [one, other] = copies.map(|copy| crate::engine::relative(root, copy));
                    let reason = format!(
                        "it needs two files that declare the same names, {one} and {other}"
                    );
                    self.linted.failed.push(unread(path.clone(), reason));
                }
                continue;
            }
            targets.push((file, Group::of(roots, target, needs)));
        }
        for group in proto_roots::grouped(targets) {
            let is_wanted = |target: &String| {
                wanted.contains(&crate::engine::relative(root, &module.dir.join(target)))
            };
            if group.targets().iter().any(is_wanted) {
                self.lint_group(project, module, wanted, &group);
            }
        }
    }

    fn wait_for_the_build(&mut self, file: &Path, path: &str, target: &str, reason: &str) {
        let certain = match alone(file, target) {
            Ok(certain) => certain,
            Err(reason) => {
                self.linted.failed.push(unread(path.to_owned(), reason));
                return;
            }
        };
        if certain.is_empty() {
            self.linted.skipped.push(Skipped::new(
                path,
                format!("waiting for an import that its build adds ({reason})"),
            ));
        }
        let found = certain
            .into_iter()
            .map(|finding| found(path.to_owned(), finding));
        self.linted.found.extend(found);
    }

    fn lint_group(
        &mut self,
        project: &Project<'_>,
        module: &Module,
        wanted: &BTreeSet<String>,
        group: &Group,
    ) {
        let root = project.root;
        let real = |staged: String| {
            group.original(&staged).map_or_else(
                || shown_folder(root, &module.dir),
                |file| crate::engine::relative(root, file),
            )
        };
        let (memory, input) = match group.stage() {
            Ok(staged) => staged,
            Err((file, error)) => {
                let path = crate::engine::relative(root, file);
                self.linted.failed.push(unread(path, error.to_string()));
                return;
            }
        };
        let report = match within(NAME, Limits::per_file(1), || buf::lint(&memory, input)) {
            Ok(Ok(report)) => report,
            Ok(Err(reason)) => {
                self.linted.failed.push(unread(real(String::new()), reason));
                return;
            }
            Err(over) => {
                self.linted
                    .failed
                    .push(unread(real(over.path), over.reason));
                return;
            }
        };
        for notice in &report.notices {
            note(format!("{}: {}", real(notice.path.clone()), notice.message));
        }
        let mut unsure = BTreeSet::new();
        for target in group.targets() {
            let staged = format!("{input}/{target}");
            let unknown = report.findings.iter().find(|found| {
                found.path == staged
                    && found.rule == buf::COMPILE
                    && found.message.starts_with(UNKNOWN)
            });
            if module.build_adds_imports
                && group.borrows(target)
                && let Some(found) = unknown
            {
                let path = real(staged);
                if wanted.contains(&path) {
                    let reason = format!(
                        "with the imports found in the project, line {} has an error ({}), and the build may add others",
                        found.range.start_line, found.message
                    );
                    self.linted.failed.push(unread(path.clone(), reason));
                }
                _ = unsure.insert(path);
            }
        }
        self.settle(report, wanted, &unsure, wanted, real);
    }
}

const WHOLE: &str = "the project";

fn shown_folder(root: &Path, dir: &Path) -> String {
    let folder = crate::engine::relative(root, dir);
    if folder.is_empty() {
        WHOLE.to_owned()
    } else {
        folder
    }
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

fn extends(text: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix("extend")
            .is_some_and(|rest| rest.starts_with(char::is_whitespace) || rest.is_empty())
            || line.contains("{ extend ")
            || line.contains("; extend ")
            || line.contains("*/ extend ")
    })
}

fn stands_without_imports(message: &str, text: &str) -> bool {
    const STARTS: [&str; 6] = [
        "unexpected ",
        "encountered unmatched ",
        "syntax error",
        "enum type must define at least one value",
        "first value of open enum must be zero",
        "use of reserved ",
    ];
    STARTS.iter().any(|start| message.starts_with(start))
        || (message.starts_with("expected ") && !message.contains(" type"))
        || message.ends_with(" declared multiple times")
        || (message.starts_with("missing ") && message.ends_with(" in declaration"))
        || message == "field number out of range"
        || (message.ends_with(" used more than once") && !extends(text))
}

fn lint_module(project: &Project<'_>, module: &Module, wanted: &BTreeSet<String>) -> Run {
    let root = project.root;
    let folder = crate::engine::relative(root, &module.dir);
    let input = if folder.is_empty() { "." } else { &folder };
    let folder = shown_folder(root, &module.dir);
    let mut run = Run::default();
    let shown = Arc::clone(&project.shown);
    let disk = Disk::new(root).showing(move |path, is_dir| is_dir || shown.contains(path));
    let mut report = match within(NAME, Limits::per_file(1), || buf::lint(&disk, input)) {
        Ok(Ok(report)) => report,
        Ok(Err(reason)) => {
            run.linted.unlinted.extend(wanted.iter().cloned());
            run.linted.failed.push(unread(folder, reason));
            return run;
        }
        Err(over) => {
            let path = Some(over.path).filter(|path| !path.is_empty());
            let path = path.unwrap_or(folder);
            run.linted.unlinted.extend(wanted.iter().cloned());
            run.linted.failed.push(unread(path, over.reason));
            return run;
        }
    };
    let plugins = std::mem::take(&mut report.plugins);
    let mut outside: Vec<String> = Vec::new();
    if !module.configured && needs_the_project(&report) {
        run.lint_with_the_project(project, module, wanted);
    } else {
        for notice in &report.notices {
            note(format!("{}: {}", notice.path, notice.message));
        }
        note_outside(wanted, &report.checked, &folder);
        outside.extend(wanted.difference(&report.checked).cloned());
        let reported = if module.configured {
            &project.configured
        } else {
            wanted
        };
        run.settle(report, wanted, &BTreeSet::new(), reported, |path| path);
    }
    run.linted.skipped.extend(
        outside
            .iter()
            .map(|path| Skipped::new(path, "in no module of buf.yaml")),
    );
    std::mem::take(&mut run.waiting)
        .into_iter()
        .for_each(note_waiting);
    run.plugins = !plugins.is_empty();
    run_plugins(project, module, wanted, &plugins, &mut run.linted);
    run
}

fn run_plugins(
    project: &Project<'_>,
    module: &Module,
    wanted: &BTreeSet<String>,
    plugins: &[String],
    linted: &mut Linted,
) {
    for config in plugins {
        if project.options.skip_plugins {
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
            |binary| official(project.root, &module.dir, &binary, Limits::per_file(wanted.len())),
        );
        match outcome {
            Ok(found) => linted.found.extend(
                found
                    .into_iter()
                    .filter(|found| wanted.contains(&found.path)),
            ),
            Err(error) => linted
                .failed
                .push(unread(config.clone(), format!("{error:#}"))),
        }
        break;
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
            has_fix: false,
            fixes: Vec::new(),
        });
    }
    Ok(found)
}
