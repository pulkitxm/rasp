use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use rasp_infra::buf;
use regex::Regex;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::Severity;

pub(crate) fn is_proto(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "proto")
}

pub(crate) fn format(text: &str) -> Result<String> {
    Ok(rasp_infra::proto::format(text)?)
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut modules: BTreeMap<Module, BTreeSet<String>> = BTreeMap::new();
    for file in files {
        let wanted = modules.entry(module(root, file)).or_default();
        _ = wanted.insert(crate::engine::relative(root, file));
    }
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut linted = Linted::default();
    for run in super::run_bounded(modules.into_iter().collect(), cores, |(module, wanted)| {
        Ok::<_, anyhow::Error>(lint_module(root, &module, &wanted))
    }) {
        let (run, notices) = run.map_err(|_| anyhow!("the Protocol Buffers linter panicked"))??;
        super::notes(&notices);
        linted.found.extend(run.found);
        linted.failed.extend(run.failed);
    }
    Ok(linted)
}

fn lint_module(root: &Path, module: &Module, wanted: &BTreeSet<String>) -> (Linted, Vec<String>) {
    let folder = crate::engine::relative(root, &module.dir);
    let (input, folder) = if folder.is_empty() {
        (".", "the project")
    } else {
        (folder.as_str(), folder.as_str())
    };
    let report = match buf::lint(&buf::Disk::new(root), input) {
        Ok(report) => report,
        Err(reason) => {
            let failure = FileFailure {
                tool: "buf",
                path: folder.to_owned(),
                reason,
            };
            let linted = Linted {
                failed: vec![failure],
                ..Linted::default()
            };
            return (linted, Vec::new());
        }
    };
    let mut unresolved: BTreeMap<String, usize> = BTreeMap::new();
    for finding in &report.findings {
        if module.build_adds_imports && finding.message == buf::MISSING_IMPORT {
            _ = unresolved
                .entry(finding.path.clone())
                .or_insert(finding.range.start_line);
        }
    }
    let mut linted = Linted::default();
    let mut notices: Vec<String> = report
        .notices
        .iter()
        .map(|notice| format!("{}: {}", notice.path, notice.message))
        .collect();
    for finding in report.findings {
        let line = finding.range.start_line.max(1);
        let column = finding.range.start_column.max(1);
        if !wanted.contains(&finding.path) {
            if finding.rule == buf::COMPILE {
                notices.push(format!(
                    "{}:{line}:{column}: {}. The buf rules were not checked in the files that need it.",
                    finding.path, finding.message
                ));
            }
        } else if !unresolved.contains_key(&finding.path) {
            linted.found.push(Found {
                rule: format!("buf/{}", finding.rule),
                severity: Severity::Error,
                path: finding.path,
                line,
                column,
                end_line: finding.range.end_line.max(1),
                end_column: finding.range.end_column.max(1),
                message: finding.message,
                fixes: Vec::new(),
            });
        }
    }
    linted.failed.extend(
        unresolved
            .into_iter()
            .filter(|(path, _)| wanted.contains(path))
            .map(|(path, line)| FileFailure {
                tool: "buf",
                path,
                reason: format!("line {line} imports a file that is not in {folder}"),
            }),
    );
    (linted, notices)
}
