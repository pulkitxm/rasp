use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context as _, Result, anyhow, bail};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::proto_roots::{self, Group, Missing, Roots};
use super::{FileFailure, Found, run_tool};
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

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let name = path.file_name().context("proto file has no name")?;
    let args = [
        "format".to_owned(),
        format!("--stdin-filepath={}", name.to_string_lossy()),
    ];
    let output = run_tool(
        &BUF,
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
        let output = run_tool(
            &BUF,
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
    configured: bool,
    build_adds_imports: bool,
}

const BUILD_FILES: [&str; 4] = ["pom.xml", "build.gradle", "build.gradle.kts", "build.sbt"];

fn module(root: &Path, roots: &Roots, file: &Path) -> Module {
    let configured = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join("buf.yaml").is_file() || dir.join("buf.work.yaml").is_file());
    Module {
        dir: configured.map_or_else(|| source_folder(root, roots, file), Path::to_path_buf),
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
    let resolved = |folder: &Path| {
        imports
            .iter()
            .filter(|import| folder.join(import).is_file())
            .count()
    };
    let best = [Some(dir), Some(root), below_source_set, below_package]
        .into_iter()
        .flatten()
        .filter(|folder| folder.starts_with(root))
        .max_by_key(|folder| resolved(folder))
        .unwrap_or(root);
    if resolved(best) > 0 {
        return best.to_path_buf();
    }
    roots
        .imported_from(file)
        .unwrap_or_else(|| best.to_path_buf())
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
    let roots = Roots::new(root);
    let mut modules: BTreeMap<Module, Vec<String>> = BTreeMap::new();
    for file in files {
        modules
            .entry(module(root, &roots, file))
            .or_default()
            .push(crate::engine::relative(root, file));
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        lint_module(root, &roots, &module, wanted)
    }) {
        let run = run.map_err(|_| anyhow!("buf lint panicked"))??;
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

type Outcome<T> = std::result::Result<T, String>;

fn annotate(dir: &Path, only: &[String], files: usize) -> Result<Outcome<Vec<Annotation>>> {
    let mut args = vec!["lint".to_owned(), "--error-format=json".to_owned()];
    args.extend(only.iter().map(|file| format!("--path={file}")));
    let run = run_tool(
        &BUF,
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
            found.path = crate::engine::relative(dir, &dir.join(&found.path));
            Ok(found)
        })
        .collect::<Result<_>>()
        .map(Ok)
}

fn broken_files(annotations: &[Annotation]) -> BTreeSet<String> {
    annotations
        .iter()
        .filter(|found| found.kind == "COMPILE")
        .map(|found| found.path.clone())
        .collect()
}

pub(super) fn imports(text: &str) -> impl Iterator<Item = &str> {
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| compile(r#"(?m)^\s*import\s+(?:public\s+|weak\s+)?["']([^"']+)["']"#));
    IMPORT
        .captures_iter(text)
        .filter_map(|import| Some(import.get(1)?.as_str()))
}

fn broken_import(
    dir: &Path,
    file: &Path,
    broken: &BTreeSet<String>,
    known: &mut HashMap<PathBuf, Option<String>>,
) -> Option<String> {
    if let Some(found) = known.get(file) {
        return found.clone();
    }
    drop(known.insert(file.to_path_buf(), None));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let found = imports(&text).find_map(|import| {
        let imported = file
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(dir))
            .map(|folder| folder.join(import))
            .find(|imported| imported.is_file())?;
        let name = crate::engine::relative(dir, &imported);
        if broken.contains(&name) {
            Some(name)
        } else {
            broken_import(dir, &imported, broken, known)
        }
    });
    drop(known.insert(file.to_path_buf(), found.clone()));
    found
}

#[derive(Default)]
struct Rest {
    unread: Vec<(String, String)>,
    failed: Vec<(String, String)>,
}

const CONFLICTS: [&str; 2] = ["declared multiple times", "used more than once"];

fn conflict(found: &Annotation) -> bool {
    found.kind == "COMPILE" && CONFLICTS.iter().any(|text| found.message.contains(text))
}

fn annotate_rest(
    dir: &Path,
    files: &[String],
    apart: bool,
    annotations: &mut Vec<Annotation>,
) -> Result<Outcome<Rest>> {
    let mut checked = Rest::default();
    let mut runs = vec![files.to_vec()];
    while let Some(run) = runs.pop() {
        let broken = broken_files(annotations);
        let mut known = HashMap::new();
        let mut rest = Vec::new();
        for file in run.into_iter().filter(|file| !broken.contains(file)) {
            match broken_import(dir, &dir.join(&file), &broken, &mut known) {
                Some(cause) => checked.unread.push((file, cause)),
                None => rest.push(file),
            }
        }
        if rest.is_empty() {
            continue;
        }
        let mut halve = |mut rest: Vec<String>| {
            runs.push(rest.split_off(rest.len() / 2));
            runs.push(rest);
        };
        let found = match annotate(dir, &rest, rest.len())? {
            Ok(found) => found,
            Err(reason) if !apart || reason.contains(MESSAGE_SET) => return Ok(Err(reason)),
            Err(_) if rest.len() > 1 => {
                halve(rest);
                continue;
            }
            Err(reason) => {
                checked
                    .failed
                    .extend(rest.into_iter().map(|file| (file, reason.clone())));
                continue;
            }
        };
        if apart && rest.len() > 1 && found.iter().any(conflict) {
            halve(rest);
            continue;
        }
        let failed = broken_files(&found);
        if let Some(cause) = failed.first().filter(|_| failed.is_subset(&broken)) {
            if rest.len() > 1 {
                halve(rest);
            } else {
                checked
                    .unread
                    .extend(rest.into_iter().map(|file| (file, cause.clone())));
            }
            continue;
        }
        annotations.extend(found);
        if !failed.is_empty() {
            runs.push(rest);
        }
    }
    Ok(Ok(checked))
}

const IMAGE: &str = "input image: ";

const MESSAGE_SET: &str = "is a MessageSet";

fn message_sets(dir: &Path, files: &[String]) -> Vec<(String, String)> {
    static OPTION: LazyLock<Regex> =
        LazyLock::new(|| compile(r"(?m)^[^/*\n]*\boption\s+message_set_wire_format\s*=\s*true\b"));
    let uses: BTreeSet<String> = super::walk(&[dir.to_path_buf()])
        .filter(|file| is_proto(&file.to_string_lossy()))
        .filter(|file| {
            std::fs::read(file).is_ok_and(|text| OPTION.is_match(&String::from_utf8_lossy(&text)))
        })
        .map(|file| crate::engine::relative(dir, &file))
        .collect();
    let mut known = HashMap::new();
    files
        .iter()
        .filter_map(|file| {
            let cause = if uses.contains(file) {
                file.clone()
            } else {
                broken_import(dir, &dir.join(file), &uses, &mut known)?
            };
            Some((file.clone(), cause))
        })
        .collect()
}

struct Checked<'a> {
    root: &'a Path,
    linted: Linted,
}

impl Checked<'_> {
    fn failed(&mut self, path: String, reason: String) {
        self.linted.failed.push(FileFailure {
            tool: "buf",
            path,
            reason,
        });
    }

    fn found(&mut self, path: String, annotation: &Annotation) {
        self.linted.found.push(Found {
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

    fn message_sets(
        &mut self,
        dir: &Path,
        files: &[String],
        real: impl Fn(&str) -> String,
    ) -> Vec<String> {
        let mut rest = files.to_vec();
        for (file, cause) in message_sets(dir, files) {
            rest.retain(|kept| *kept != file);
            let reason = "uses message_set_wire_format, which buf cannot read";
            let reason = if cause == file {
                format!("it {reason}")
            } else {
                format!("it needs {}, which {reason}", real(&cause))
            };
            self.failed(real(&file), reason);
        }
        rest
    }

    fn needs(&mut self, path: String, needed: &str, error: &Annotation) {
        self.failed(
            path,
            format!(
                "it needs {needed}, which has an error in line {}: {}",
                error.start_line, error.message
            ),
        );
    }

    fn group(&mut self, group: &Group) -> Result<()> {
        let stage = group.stage()?;
        let targets = group.targets();
        let real = |name: &str| {
            group.original(name).map_or_else(
                || name.to_owned(),
                |file| crate::engine::relative(self.root, file),
            )
        };
        let outcome = annotate(stage.path(), &targets, targets.len())?;
        let annotations = match outcome {
            Ok(annotations) if targets.len() == 1 || broken_files(&annotations).is_empty() => {
                annotations
            }
            Err(reason) if targets.len() == 1 && reason.contains(MESSAGE_SET) => {
                let rest = self.message_sets(stage.path(), &targets, real);
                for target in &rest {
                    self.failed(real(target), reason.clone());
                }
                return Ok(());
            }
            Err(reason) if targets.len() == 1 => {
                for target in &targets {
                    self.failed(real(target), reason.clone());
                }
                return Ok(());
            }
            _ => {
                for alone in group.apart() {
                    self.group(&alone)?;
                }
                return Ok(());
            }
        };
        for target in &targets {
            let own: Vec<&Annotation> = annotations
                .iter()
                .filter(|found| found.path == *target)
                .collect();
            let elsewhere = annotations
                .iter()
                .find(|found| found.kind == "COMPILE" && !targets.contains(&found.path));
            if let Some(error) = elsewhere.filter(|_| own.is_empty()) {
                self.needs(real(target), &real(&error.path), error);
            }
            for annotation in own {
                self.found(real(target), annotation);
            }
        }
        Ok(())
    }

    fn unresolved(&mut self, roots: &Roots, path: &str, line: usize) {
        let text = std::fs::read_to_string(self.root.join(path)).unwrap_or_default();
        let wanted: Vec<&str> = imports(&text).collect();
        let named = text
            .lines()
            .nth(line.saturating_sub(1))
            .and_then(|line| imports(line).next());
        let reason = match named.map(|import| (import, roots.find(import, &wanted))) {
            None => format!("line {line} imports a file that is not in the project"),
            Some((import, Err(Missing::Several(files)))) => format!(
                "line {line} imports {import}, which could be any of {}; a buf.yaml says which",
                files.join(", ")
            ),
            Some((import, _)) => {
                format!("line {line} imports {import}, which is not in the project")
            }
        };
        self.failed(path.to_owned(), reason);
    }
}

fn borrowers(
    root: &Path,
    roots: &Roots,
    dir: &Path,
    wanted: Vec<String>,
) -> (Vec<Group>, Vec<String>) {
    let mut targets = Vec::new();
    let mut rest = Vec::new();
    for file in wanted {
        let target = crate::engine::relative(dir, &root.join(&file));
        let needs = roots.needs(dir, &target);
        if needs.borrowed && needs.complete {
            targets.push((target, needs));
        } else {
            rest.push(file);
        }
    }
    (proto_roots::grouped(targets), rest)
}

fn lint_module(
    root: &Path,
    roots: &Roots,
    module: &Module,
    mut wanted: Vec<String>,
) -> Result<Linted> {
    let dir = &module.dir;
    let mut checked = Checked {
        root,
        linted: Linted::default(),
    };
    let folder = Some(crate::engine::relative(root, dir))
        .filter(|folder| !folder.is_empty())
        .unwrap_or_else(|| "the project".to_owned());
    let in_module = |file: &String| crate::engine::relative(dir, &root.join(file));
    let in_project = |file: &str| crate::engine::relative(root, &dir.join(file));
    let mut outcome = annotate(dir, &[], wanted.len())?;
    if matches!(&outcome, Err(reason) if reason.contains(MESSAGE_SET)) {
        let files: Vec<String> = wanted.iter().map(in_module).collect();
        let rest = checked.message_sets(dir, &files, in_project);
        wanted = rest.iter().map(|file| in_project(file)).collect();
        if wanted.is_empty() {
            return Ok(checked.linted);
        }
        let files: Vec<String> = wanted.iter().map(in_module).collect();
        outcome = annotate(dir, &files, files.len())?;
    }
    let mut conflicts = false;
    let mut annotations = match outcome {
        Ok(annotations) => annotations,
        Err(reason) if !module.configured && reason.contains(IMAGE) => {
            conflicts = true;
            Vec::new()
        }
        Err(reason) => {
            checked.failed(folder, reason);
            return Ok(checked.linted);
        }
    };
    if !module.configured && annotations.iter().any(conflict) {
        conflicts = true;
        annotations.retain(|found| !conflict(found));
    }
    if !module.configured && annotations.iter().any(|found| found.message == NO_IMPORT) {
        let (groups, rest) = borrowers(root, roots, dir, wanted);
        wanted = rest;
        for group in &groups {
            checked.group(group)?;
        }
    }
    if (conflicts || !broken_files(&annotations).is_empty()) && !wanted.is_empty() {
        let files: Vec<String> = wanted.iter().map(in_module).collect();
        let apart = !module.configured;
        let mut rest = annotate_rest(dir, &files, apart, &mut annotations)?;
        if matches!(&rest, Err(reason) if reason.contains(MESSAGE_SET)) {
            let files = checked.message_sets(dir, &files, in_project);
            rest = annotate_rest(dir, &files, apart, &mut annotations)?;
        }
        let Rest { unread, failed } = match rest {
            Ok(rest) => rest,
            Err(reason) => {
                checked.failed(folder, reason);
                Rest::default()
            }
        };
        for (file, reason) in failed {
            checked.failed(in_project(&file), reason);
        }
        for (file, cause) in unread {
            let needed = in_project(&cause);
            let error = annotations.iter().find(|found| found.path == cause);
            if let Some(error) = error.filter(|_| !wanted.contains(&needed)) {
                checked.needs(in_project(&file), &needed, error);
            }
        }
    }
    let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
    if module.build_adds_imports {
        for annotation in annotations
            .iter()
            .filter(|found| found.message == NO_IMPORT)
        {
            _ = unresolved
                .entry(in_project(&annotation.path))
                .or_insert(annotation.start_line);
        }
    }
    for annotation in &annotations {
        let path = in_project(&annotation.path);
        if wanted.contains(&path) && !unresolved.contains_key(&path) {
            checked.found(path, annotation);
        }
    }
    for (path, line) in unresolved {
        if wanted.contains(&path) {
            checked.unresolved(roots, &path, line);
        }
    }
    Ok(checked.linted)
}
