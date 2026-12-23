use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result, bail};
use rasp_ci::Severity;
use rasp_ci::shell::{Dialect, Issue, Script};
use serde::Deserialize;

use super::managed::NotInstalled;
use super::shell::SHELLCHECK;
use super::{Crashed, FileFailure, ScriptsUnchecked, cores, run_bounded, run_tool};
use crate::child::Stopped;

const SCRIPTS_PER_RUN: usize = 64;
const BYTES_PER_RUN: usize = 256 << 10;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Task<'a> {
    dialect: Option<&'static str>,
    excluded: &'a [u32],
    text: &'a str,
}

impl<'a> From<&'a Script> for Task<'a> {
    fn from(script: &'a Script) -> Self {
        Self {
            dialect: script.dialect.map(dialect),
            excluded: script.excluded,
            text: &script.text,
        }
    }
}

fn batches<'a>(mut tasks: &'a [(Task<'a>, PathBuf)]) -> Vec<&'a [(Task<'a>, PathBuf)]> {
    let mut found = Vec::new();
    while !tasks.is_empty() {
        let mut bytes = 0;
        let fitting = tasks.iter().take(SCRIPTS_PER_RUN).take_while(|(task, _)| {
            bytes += task.text.len();
            bytes <= BYTES_PER_RUN
        });
        let (batch, rest) = tasks.split_at(fitting.count().max(1));
        found.push(batch);
        tasks = rest;
    }
    found
}

const HARMLESS: &str = "true\n";

pub(super) struct Shellcheck<'a> {
    pub(super) linter: &'static str,
    pub(super) root: &'a Path,
    pub(super) follow_sources: bool,
}

#[derive(Deserialize)]
struct Comment {
    file: PathBuf,
    line: usize,
    column: usize,
    level: String,
    code: u32,
    message: String,
}

pub(super) struct Embedded<'a> {
    pub(super) path: &'a str,
    pub(super) scripts: &'a [Script],
    pub(super) lines: Vec<usize>,
}

pub(super) struct Checked {
    pub(super) issues: Vec<Vec<Vec<Issue>>>,
    pub(super) failed: Vec<FileFailure>,
    pub(super) unchecked: Option<anyhow::Error>,
}

fn stop_of(error: &anyhow::Error) -> Option<String> {
    let stopped = error.downcast_ref::<Stopped>().map(ToString::to_string);
    stopped.or_else(|| error.downcast_ref::<Crashed>().map(ToString::to_string))
}

impl Shellcheck<'_> {
    pub(super) fn check_files(&self, files: &[Embedded<'_>]) -> Checked {
        let scripts: Vec<&Script> = files.iter().flat_map(|file| file.scripts).collect();
        let mut results: Vec<Result<Vec<Issue>, String>> = vec![Ok(Vec::new()); scripts.len()];
        let unchecked = self.check(&scripts, &mut results).err().map(|error| {
            if error.is::<NotInstalled>() {
                return error;
            }
            error.context(ScriptsUnchecked {
                tool: SHELLCHECK.name,
                linter: self.linter,
            })
        });
        let mut results = results.into_iter();
        let mut issues = Vec::new();
        let mut failed = Vec::new();
        for file in files {
            let mut found = Vec::with_capacity(file.scripts.len());
            for (line, result) in file.lines.iter().zip(results.by_ref()) {
                found.push(result.unwrap_or_else(|reason| {
                    failed.push(FileFailure {
                        tool: SHELLCHECK.name,
                        path: file.path.to_owned(),
                        reason: format!("{reason} on the script at line {line}"),
                    });
                    Vec::new()
                }));
            }
            issues.push(found);
        }
        Checked {
            issues,
            failed,
            unchecked,
        }
    }

    fn check(&self, scripts: &[&Script], checked: &mut [Result<Vec<Issue>, String>]) -> Result<()> {
        if scripts.is_empty() {
            return Ok(());
        }
        let mut uses: BTreeMap<Task<'_>, Vec<usize>> = BTreeMap::new();
        for (index, script) in scripts.iter().enumerate() {
            uses.entry(Task::from(*script)).or_default().push(index);
        }
        let dir = tempfile::tempdir().context("cannot create a directory for the scripts")?;
        let mut tasks = Vec::new();
        for (index, task) in uses.keys().enumerate() {
            let path = dir.path().join(index.to_string());
            std::fs::write(&path, task.text)
                .with_context(|| format!("cannot write {}", path.display()))?;
            tasks.push((*task, path));
        }
        let runs = tasks
            .chunk_by(|(a, _), (b, _)| (a.dialect, a.excluded) == (b.dialect, b.excluded))
            .flat_map(batches)
            .collect();
        let mut results = Vec::new();
        let harmless = Task {
            dialect: tasks.first().and_then(|(task, _)| task.dialect),
            excluded: &[],
            text: HARMLESS,
        };
        let harmless = (harmless, dir.path().join("harmless"));
        std::fs::write(&harmless.1, HARMLESS)
            .with_context(|| format!("cannot write {}", harmless.1.display()))?;
        let probe = LazyLock::new(|| self.run(std::slice::from_ref(&harmless)).is_ok());
        let broken = AtomicBool::new(false);
        for result in run_bounded(runs, cores(), |run| self.run_apart(run, &broken, || *probe)) {
            results.extend(result.map_err(|_| anyhow::anyhow!("shellcheck panicked"))?);
        }
        let mut outcome = Ok(());
        for (indexes, result) in uses.values().zip(results) {
            let result = match result {
                Ok(found) => Ok(found),
                Err(error) => {
                    let reason = stop_of(&error).filter(|_| !broken.load(Ordering::Relaxed));
                    let Some(reason) = reason else {
                        outcome = outcome.and(Err(error));
                        continue;
                    };
                    Err(reason)
                }
            };
            for index in indexes {
                if let Some(slot) = checked.get_mut(*index) {
                    slot.clone_from(&result);
                }
            }
        }
        outcome
    }

    fn run_apart(
        &self,
        tasks: &[(Task<'_>, PathBuf)],
        broken: &AtomicBool,
        works: impl Fn() -> bool,
    ) -> Vec<Result<Vec<Issue>>> {
        let result = if broken.load(Ordering::Relaxed) {
            Err(Crashed("shellcheck does not work".to_owned()).into())
        } else {
            self.run(tasks)
        };
        let error = match result {
            Ok(issues) => return issues.into_iter().map(Ok).collect(),
            Err(error) => error,
        };
        if stop_of(&error).is_some() && !works() {
            broken.store(true, Ordering::Relaxed);
        } else if stop_of(&error).is_some() && tasks.len() > 1 {
            let alone = tasks.iter().map(std::slice::from_ref).collect();
            return run_bounded(alone, cores().div_ceil(2), |task| self.run(task))
                .into_iter()
                .map(|result| {
                    result
                        .map_err(|_| anyhow::anyhow!("shellcheck panicked"))?
                        .map(|issues| issues.into_iter().flatten().collect())
                })
                .collect();
        }
        std::iter::once(Err(error))
            .chain(tasks.iter().skip(1).map(|_| Ok(Vec::new())))
            .collect()
    }

    fn run(&self, tasks: &[(Task<'_>, PathBuf)]) -> Result<Vec<Vec<Issue>>> {
        let Some((first, _)) = tasks.first() else {
            return Ok(Vec::new());
        };
        let excluded: Vec<String> = first.excluded.iter().map(u32::to_string).collect();
        let mut args = ["--norc", "-f", "json"].map(str::to_owned).to_vec();
        args.push(format!("--exclude={}", excluded.join(",")));
        args.extend(first.dialect.map(|dialect| format!("--shell={dialect}")));
        if self.follow_sources {
            args.push("-x".to_owned());
        }
        args.extend(tasks.iter().map(|(_, path)| path.display().to_string()));
        let output = run_tool(
            &SHELLCHECK,
            &args,
            None,
            Some(self.root),
            crate::child::Limits::per_batch(tasks.len()),
        )?;
        if output.status.code().is_none_or(|code| code > 1) {
            bail!(Crashed(format!(
                "shellcheck failed: {}",
                super::reason(&output)
            )));
        }
        let comments: Vec<Comment> = serde_json::from_slice(&output.stdout)
            .map_err(|_| Crashed("shellcheck printed invalid JSON".to_owned()))?;
        let mut issues = vec![Vec::new(); tasks.len()];
        for comment in comments {
            let own = tasks.iter().position(|(_, path)| *path == comment.file);
            if let Some(slot) = own.and_then(|index| issues.get_mut(index)) {
                slot.push(Issue {
                    code: comment.code,
                    severity: severity(&comment.level),
                    line: comment.line,
                    column: comment.column,
                    message: comment.message,
                });
            }
        }
        Ok(issues)
    }
}

const fn dialect(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Sh => "sh",
        Dialect::Bash => "bash",
        Dialect::Dash => "dash",
        Dialect::Ksh => "ksh",
    }
}

fn severity(level: &str) -> Severity {
    match level {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        "info" => Severity::Info,
        _ => Severity::Style,
    }
}
